// Campaign offers (ADR 0056), the live part: the signed-in account's offers (read once per page
// load, and again after an import or a claim), whether the pop-up has shown in this page load, and
// claiming one through Polar's checkout. Whether a trial started is never decided here: after the
// checkout the offer and the subscription are asked for until the webhook has marked it CLAIMED.
//
//   idle → starting → paying → confirming → idle (CLAIMED, or the trial runs)
//                       ↘ idle (closed without paying: the offer reads PENDING)   ↘ slow (keeps asking)
//        ↘ idle with an error sentence
import { gql } from '$lib/api';
import { CLAIM_CAMPAIGN_OFFER, DISMISS_CAMPAIGN_OFFER, MY_CAMPAIGN_OFFERS, MY_SUBSCRIPTION } from '$lib/queries';
import { openPolar, type PolarEvent } from '$lib/shop/polar';
import { safeCheckoutUrl } from '$lib/shop/shop';
import { trialConfirmed } from '$lib/shop/trial';
import { loadMe } from '$lib/tool/session.svelte';
import { notify } from '$lib/tool/notices.svelte';
import { changesOffers, claimMessage, type Offer } from './offer';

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
}>({ offers: null, phase: 'idle', claiming: null, error: null, shown: false });

/** How often and how long the claim is asked about (tests make them short). */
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
    })
    .catch(() => {
      // An offer is a bonus: a failed read leaves the page as it is.
    })
    .finally(() => (reading = null));
  return reading;
}

/** An import brought emotes in: the import may have made an offer (the server works it out on read). */
export function noteImport(): Promise<void> {
  return loadOffers(true);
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
  /** Right before Polar's window opens (a dialog must close first: the page behind it is inert). */
  beforeOpen?: () => void;
  /** Polar's window said the checkout went through. Without it the trial is awaited right here. */
  onpaid?: (checkoutId: string) => void;
  /** Polar's window was closed without finishing. */
  onclosed?: () => void;
  /** The trial is confirmed (after awaiting it here). */
  ondone?: () => void;
};

/** Claims an offer, or picks up its unfinished checkout (the server hands the open one out again). */
export async function claimOffer(campaignId: string, opts: ClaimOptions = {}): Promise<void> {
  if (campaigns.phase !== 'idle') return;
  const mine = ++gen;
  campaigns.phase = 'starting';
  campaigns.claiming = campaignId;
  campaigns.error = null;
  try {
    const { claimCampaignOffer: co } = await gql(CLAIM_CAMPAIGN_OFFER, { campaignId });
    if (mine !== gen) return;
    const url = safeCheckoutUrl(co.checkoutUrl);
    if (!url) {
      campaigns.phase = 'idle';
      campaigns.error = 'Couldn’t open the checkout securely. Nothing was charged. Try again in a moment.';
      return;
    }
    // From the first checkout on, the offer reads PENDING until it is claimed.
    const o = campaigns.offers?.find((x) => x.campaignId === campaignId);
    if (o && o.state === 'ELIGIBLE') o.state = 'PENDING';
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
    openPolar(url, onevent).catch(() => {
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
 * Asks until the trial is confirmed: after Polar's window said it went through, or back from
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
  Object.assign(campaigns, { offers: null, phase: 'idle', claiming: null, error: null, shown: false });
}
