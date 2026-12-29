// Campaign offers (ADR 0056, 0081), the live part: the signed-in account's offers (read once per
// page load, and again after an import or a claim), whether the pop-up has shown in this page load,
// the gifts to thank for, and claiming an offer.
//
// Days (SUBSCRIPTION_DAYS) are given at once with no checkout: usually the import itself gives them
// (noteImport finds them and queues the thank-you), and a claim is only for imports made before the
// campaign started. A Polar trial (SUBSCRIPTION_TRIAL) goes through Polar's checkout; whether it
// started is never decided here: after the checkout the offer and the subscription are asked for
// until the webhook has marked it CLAIMED.
//
//   days:  idle → starting → idle (CLAIMED and thanked, or an error sentence)
//   trial: idle → starting → paying → confirming → idle (CLAIMED, or the trial runs)
//                              ↘ idle (closed without paying: the offer reads PENDING)   ↘ slow
import { gql } from '$lib/api';
import { CLAIM_CAMPAIGN_OFFER, DISMISS_CAMPAIGN_OFFER, MY_CAMPAIGN_OFFERS, MY_SUBSCRIPTION } from '$lib/queries';
import { openPayment, type PolarEvent } from '$lib/shop/polar';
import { safeCheckoutUrl } from '$lib/shop/shop';
import { trialConfirmed } from '$lib/shop/trial';
import { stillMe } from '$lib/tool/same-account';
import { loadMe } from '$lib/tool/session.svelte';
import { notify } from '$lib/tool/notices.svelte';
import { changesOffers, claimMessage, daysText, newlyGiven, unthanked, type Offer } from './offer';

export type ClaimPhase = 'idle' | 'starting' | 'paying' | 'confirming' | 'slow';

export const campaigns = $state<{
  /** null until read (or when the read failed: the offers just don't show). */
  offers: Offer[] | null;
  phase: ClaimPhase;
  /** The campaign being claimed (its error shows next to it). */
  claiming: string | null;
  error: string | null;
  /** The pop-up has opened in this page load: it doesn't open again until the next one. */
  shown: boolean;
  /** Gifts given in this page load (an import or a claim) that the pop-up hasn't thanked for yet. */
  given: Offer[];
}>({ offers: null, phase: 'idle', claiming: null, error: null, shown: false, given: [] });

/** How often and how long a trial's checkout is asked about (tests make them short). */
export const timing = { poll: 2500, slow: 60_000, giveUp: 10 * 60_000 };

let reading: Promise<void> | null = null;
let read = false;

/** Reads the offers once per page load; `fresh` reads them again (after an import, a claim, an error). */
export function loadOffers(fresh = false): Promise<void> {
  if (reading) return fresh ? reading.then(() => loadOffers(true)) : reading;
  if (read && !fresh) return Promise.resolve();
  reading = gql(MY_CAMPAIGN_OFFERS, {})
    .then((r) => {
      campaigns.offers = r.myCampaignOffers as Offer[];
      read = true;
      queue(unthanked(campaigns.offers));
    })
    .catch(() => {
      // An offer is a bonus: a failed read leaves the page as it is.
    })
    .finally(() => (reading = null));
  return reading;
}

/** Queues the thank-you for gifts not queued yet. */
function queue(gifts: Offer[]): void {
  campaigns.given.push(...gifts.filter((g) => !campaigns.given.some((x) => x.campaignId === g.campaignId)));
}

/** Queues the thank-you for gifts given just now, and shows the new subscription. */
function thank(gifts: Offer[]): void {
  if (!gifts.length) return;
  queue(gifts);
  void loadMe({ fresh: true }).catch(() => {});
}

/**
 * An import brought emotes in. A running campaign the import opened has given its days already
 * (on the server, with the import): read the offers again and queue the thank-you for each.
 */
export async function noteImport(): Promise<void> {
  const before = campaigns.offers ? campaigns.offers.map((o) => ({ ...o })) : read ? [] : null;
  await loadOffers(true);
  // Unread before (a failed first read): only what isn't CLAIMED is known to be new, so thank for nothing.
  if (before) thank(newlyGiven(before, campaigns.offers));
}

/** The pop-up thanked for a gift: put away, so no visit thanks for it again. */
export function thanked(campaignId: string): void {
  campaigns.given = campaigns.given.filter((g) => g.campaignId !== campaignId);
  dismissOffer(campaignId);
}

/** Puts the pop-up away for this campaign (remembered on the server; the subscription page keeps the offer). */
export function dismissOffer(campaignId: string): void {
  const o = campaigns.offers?.find((x) => x.campaignId === campaignId);
  if (o) o.dismissed = true;
  void gql(DISMISS_CAMPAIGN_OFFER, { campaignId }).catch(() => {});
}

let gen = 0;
let timer: ReturnType<typeof setTimeout> | undefined;
const stop = () => {
  clearTimeout(timer);
  timer = undefined;
};

type ClaimOptions = {
  /** A trial: right before Polar's window opens (a dialog must close first: the page behind it is inert). */
  beforeOpen?: () => void;
  /** A trial: Polar's window said the checkout went through. Without it the trial is awaited right here. */
  onpaid?: (checkoutId: string) => void;
  /** A trial: Polar's window was closed without finishing. */
  onclosed?: () => void;
  /** The days were given, or the trial is confirmed (after awaiting it here). */
  ondone?: () => void;
};

/** Claims an offer: days are given at once; a trial opens Polar's checkout (or its unfinished one again). */
export async function claimOffer(campaignId: string, opts: ClaimOptions = {}): Promise<void> {
  if (campaigns.phase !== 'idle') return;
  const mine = ++gen;
  campaigns.phase = 'starting';
  campaigns.claiming = campaignId;
  campaigns.error = null;
  try {
    // Another account signed in meanwhile: the page is loading again.
    if (!(await stillMe())) return;
    const { claimCampaignOffer: got } = await gql(CLAIM_CAMPAIGN_OFFER, { campaignId });
    if (mine !== gen) return;
    const list = campaigns.offers ?? [];
    const i = list.findIndex((x) => x.campaignId === campaignId);
    const offer = { ...(i >= 0 ? list[i] : {}), ...(got.offer as Offer) } as Offer;
    if (i >= 0) list[i] = offer;
    else campaigns.offers = [...list, offer];
    if (!got.checkout) {
      campaigns.phase = 'idle';
      campaigns.claiming = null;
      // Thanked here and now: no later visit thanks for it again.
      dismissOffer(campaignId);
      notify(`${daysText(offer.trialDays)} added to your subscription. Thank you!`);
      void loadMe({ fresh: true }).catch(() => {});
      opts.ondone?.();
      return;
    }
    const co = got.checkout;
    const url = safeCheckoutUrl(co.checkoutUrl);
    if (!url) {
      campaigns.phase = 'idle';
      campaigns.error = 'Couldn’t open the checkout securely. Nothing was charged. Try again in a moment.';
      return;
    }
    campaigns.phase = 'paying';
    opts.beforeOpen?.();
    const onevent = (e: PolarEvent) => {
      if (mine !== gen) return;
      if (e.name === 'success') {
        if (opts.onpaid) {
          campaigns.phase = 'idle';
          opts.onpaid(co.transactionId);
        } else watchClaim(campaignId, opts.ondone);
      } else if (campaigns.phase === 'paying') {
        campaigns.phase = 'idle';
        void loadOffers(true);
        opts.onclosed?.();
      }
    };
    // The overlay couldn't load: Polar's hosted page, which comes back to /me/subscription?campaign=.
    openPayment(url, onevent).catch(() => {
      if (mine === gen && campaigns.phase === 'paying') window.location.assign(url);
    });
  } catch (e) {
    if (mine !== gen) return;
    campaigns.phase = 'idle';
    campaigns.error = claimMessage(e);
    if (changesOffers(e)) void loadOffers(true);
  }
}

/** Done: the campaign is CLAIMED, or (a campaign that ended meanwhile isn't listed) the trial runs. */
async function settledNow(campaignId: string | null): Promise<boolean | 'refused'> {
  const [offers, billing] = await Promise.allSettled([gql(MY_CAMPAIGN_OFFERS, {}), gql(MY_SUBSCRIPTION, {})]);
  if (offers.status === 'fulfilled') {
    const list = offers.value.myCampaignOffers as Offer[];
    campaigns.offers = list;
    read = true;
    const mine = campaignId ? list.filter((o) => o.campaignId === campaignId) : list;
    if (mine.some((o) => o.state === 'CLAIMED')) return true;
    if (campaignId && mine.length && mine.every((o) => o.state === 'NOT_ELIGIBLE')) return 'refused';
  }
  return billing.status === 'fulfilled' && trialConfirmed(billing.value.mySubscription);
}

/**
 * Asks until a trial is confirmed: after Polar's window said it went through, or back from
 * Polar's hosted page (`?campaign=`, where the campaign isn't known: any claimed offer counts).
 */
export function watchClaim(campaignId: string | null = null, ondone?: () => void): void {
  const mine = ++gen;
  stop();
  campaigns.phase = 'confirming';
  campaigns.claiming = campaignId;
  campaigns.error = null;
  const since = Date.now();
  const look = async () => {
    const done = await settledNow(campaignId).catch(() => false);
    if (mine !== gen) return;
    if (done === true) {
      campaigns.phase = 'idle';
      campaigns.claiming = null;
      notify('Your free trial has started.');
      void loadMe({ fresh: true }).catch(() => {});
      ondone?.();
      return;
    }
    if (done === 'refused') {
      campaigns.phase = 'idle';
      return;
    }
    const waited = Date.now() - since;
    if (waited >= timing.giveUp) {
      campaigns.phase = 'idle';
      campaigns.error = 'Your trial isn’t confirmed yet. It shows here once it is; reload the page in a while to check.';
      return;
    }
    if (waited >= timing.slow) campaigns.phase = 'slow';
    timer = setTimeout(look, timing.poll);
  };
  timer = setTimeout(look, 0);
}

/** A claim error is shown until the person acts again. */
export function clearClaimError(): void {
  campaigns.error = null;
}

/** Leaving the subscription page: stop asking. The offers and `shown` stay for this page load. */
export function stopWatching(): void {
  gen++;
  stop();
  if (campaigns.phase !== 'paying') campaigns.phase = 'idle';
  campaigns.error = null;
}

/** For tests: everything back to a new page load. */
export function resetCampaigns(): void {
  gen++;
  stop();
  reading = null;
  read = false;
  Object.assign(campaigns, { offers: null, phase: 'idle', claiming: null, error: null, shown: false, given: [] });
}
