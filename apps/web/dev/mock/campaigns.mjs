// Mock API: campaigns (ADR 0056, 0081). SAMPLE DATA ONLY: one running campaign ("imported emotes"
// gets 30 free days), one draft and one Polar trial that ended. Operations are answered by name
// (signed-in/index.mjs). Staff operations need the mock's admin account.
//
// An import in this mock run (./imports.mjs) that brought an emote in gives every running campaign's
// days at once, as the API does; a Polar trial waits for a claim and a checkout. MOCK_CAMPAIGN says
// where the account starts: eligible (an earlier import: offers wait for a claim) | claimed | linked
// (a sign-in just linked Kick: the link campaign gave its 14 days, not thanked for yet) | none (default)
// | move (paid at Polar while Stripe sells: the campaign for moving, ADR 0106; use with MOCK_MOVE=1 to have a renewing subscription to move).
// MOCK_CAMPAIGN_REWARD=trial: the running campaign is a Polar trial, whose checkout finishes after
// PAY_DELAY ms, as the webhook would. MOCK_CAMPAIGNS=off: no campaign runs.
import { signedInCampaignRules } from './campaign-rules.mjs';
import { HELP, ME_SUMMARY, PAY_PAGE, PAYMENT_PROVIDER } from './config.mjs';
import { JOBS } from './imports.mjs';
import { err } from './sets.mjs';
import { beginMove, beginTrial, canMoveNow, giveDays, settle, subscriptionEndsAt, trialPending } from './subscription.mjs';

const DAY = 86_400_000;
const iso = (ms) => new Date(ms).toISOString();
const START = (process.env.MOCK_CAMPAIGN ?? 'none').toLowerCase().replace('-', '_');
const cid = (n) => `01JD8XCAMPAIGN${String(n).padStart(12, '0')}`;
let seq = 10;

const now = Date.now();
const campaign = (n, o) => ({
  id: cid(n), name: 'Campaign', title: 'Your first month is on us', body: null, trigger: 'EMOTE_IMPORT', reward: 'SUBSCRIPTION_DAYS',
  trialDays: 30, autoRenew: false, repeat: 'ONCE', enabled: true, startsAt: iso(now - 5 * DAY), endsAt: iso(now + 25 * DAY), note: null,
  triggered: 0, started: 0, claimed: 0, createdAt: iso(now - 6 * DAY), updatedAt: iso(now - 6 * DAY), ...o,
});
const CAMPAIGNS = (process.env.MOCK_CAMPAIGNS === 'off' || HELP) ? [] : [
  campaign(1, { name: 'Import thank-you, December', title: 'Your first month is on us', body: 'You brought your emotes over. Here is everything a subscription gives, free for 30 days.', reward: process.env.MOCK_CAMPAIGN_REWARD === 'trial' ? 'SUBSCRIPTION_TRIAL' : 'SUBSCRIPTION_DAYS', triggered: 412, started: 96, claimed: 71, note: 'Owner: push imports before the holidays' }),
  campaign(2, { name: 'Import trial, January', enabled: false, startsAt: iso(now + 26 * DAY), endsAt: iso(now + 57 * DAY), triggered: 412 }),
  campaign(3, { name: 'Import trial, pilot', startsAt: iso(now - 40 * DAY), endsAt: iso(now - 10 * DAY), trialDays: 14, triggered: 412, started: 30, claimed: 22, autoRenew: true, reward: 'SUBSCRIPTION_TRIAL' }),
  // Opened by the seeded rule platform-link (ADR 0082): offered only once it has given its days.
  campaign(4, { name: 'Link another platform', title: '14 days on us for linking', body: 'You linked another platform to your account. Here are 14 days of everything a subscription gives, as a thank-you.', trigger: 'RULES', repeat: 'PER_TRIGGER', trialDays: 14, startsAt: iso(now - 2 * DAY), endsAt: null, triggered: 58, started: 58, claimed: 58 }),
  ...(START === 'move' ? [campaign(5, { name: 'Move from Polar to Stripe', title: 'Move to Stripe, get 30 days free', trigger: 'PROVIDER_MOVE', reward: 'SUBSCRIPTION_TRIAL', autoRenew: true, startsAt: iso(now - DAY), endsAt: null, triggered: 37, started: 9, claimed: 7 })] : []),
];

// The signed-in account's claim rows, by campaign: { dismissed, started, claimed, checkouts }.
const CLAIMS = new Map();
const claimOf = (id) => {
  if (!CLAIMS.has(id)) CLAIMS.set(id, { dismissed: false, started: false, claimed: false, checkouts: 0 });
  return CLAIMS.get(id);
};
if (START === 'claimed') for (const c of CAMPAIGNS) claimOf(c.id).claimed = true;

const active = (c) => c.enabled && Date.parse(c.startsAt) <= Date.now() && (!c.endsAt || Date.parse(c.endsAt) > Date.now());
const imported = () => JOBS.some((j) => j.items.some((i) => i.outcome === 'IMPORTED'));
const triggered = () => !['none', 'linked', 'move'].includes(START) || imported();

const opened = (c) => c.trigger === 'PROVIDER_MOVE' || triggered();

/** Gives a campaign's days: marked claimed, the days queued after the running time. */
function give(c) {
  claimOf(c.id).claimed = true;
  claimOf(c.id).claimedAt = iso(Date.now());
  c.started += 1;
  c.claimed += 1;
  giveDays(c.trialDays);
}
if (START === 'linked') {
  const c = CAMPAIGNS.find((x) => x.trigger === 'RULES');
  if (c) {
    give(c);
    claimOf(c.id).claimedAt = iso(Date.now() - 2 * 60_000);
  }
}
/** An import that brought an emote in gives every running campaign not given yet, as the API does.
 * The sample import from before the mock started gave nothing: its offers wait for a claim. */
const importsDone = () => JOBS.filter((j) => j.items.some((i) => i.outcome === 'IMPORTED')).length;
let seenJobs = importsDone();
function giveOnImport() {
  const done = importsDone();
  if (done === seenJobs) return;
  seenJobs = done;
  for (const c of CAMPAIGNS) if (active(c) && c.trigger === 'EMOTE_IMPORT' && !claimOf(c.id).claimed && c.reward === 'SUBSCRIPTION_DAYS') give(c);
}

const out = (c) => ({ ...c, active: active(c) });
function offerOut(c) {
  const k = claimOf(c.id);
  return { campaignId: c.id, title: c.title, body: c.body, trigger: c.trigger, reward: c.reward, trialDays: c.trialDays, autoRenew: c.autoRenew,
    endsAt: c.endsAt, state: k.claimed ? 'CLAIMED' : k.started ? 'PENDING' : 'ELIGIBLE', dismissed: k.dismissed, reason: null,
    claimedAt: k.claimed ? (k.claimedAt ?? c.startsAt) : null, trialStartsAt: trialStart(c),
    moves: c.trigger === 'PROVIDER_MOVE' && !k.claimed && canMoveNow(),
    firstPaymentAt: c.reward === 'SUBSCRIPTION_TRIAL' && !k.claimed ? iso((Date.parse(trialStart(c) ?? '') || Date.now()) + c.trialDays * DAY) : null };
}
/** A trial still to claim starts after the running time (ADR 0085): when that ends, else null. */
function trialStart(c) {
  if (c.reward !== 'SUBSCRIPTION_TRIAL' || claimOf(c.id).claimed) return null;
  const end = Date.parse(subscriptionEndsAt() ?? '');
  return end > Date.now() ? iso(end) : null;
}
/** A campaign the account is offered: an import campaign once it imported, a rule campaign once a rule gave it. */
const offered = (c) => active(c) && (c.trigger === 'RULES' ? claimOf(c.id).claimed : opened(c));

function check(input) {
  const line = (s, max) => typeof s === 'string' && s.trim().length >= 1 && s.trim().length <= max;
  if (!line(input.name, 80)) return err('The name takes 1 to 80 characters.', 'bad_name');
  if (!line(input.title, 80)) return err('The headline takes 1 to 80 characters.', 'bad_title');
  if ((input.body ?? '').trim().length > 300) return err('The text takes 1 to 300 characters.', 'bad_body');
  if ((input.note ?? '').trim().length > 200) return err('The note takes 1 to 200 characters.', 'bad_note');
  if (!Number.isInteger(input.trialDays) || input.trialDays < 1 || input.trialDays > 1000) return err('A campaign gives 1 to 1.000 days.', 'bad_days');
  if ((input.reward === 'SUBSCRIPTION_TRIAL' || input.trigger === 'PROVIDER_MOVE') && input.trialDays > 730) return err('A free trial takes 1 to 730 days.', 'bad_days');
  const start = input.startsAt ? Date.parse(input.startsAt) : Date.now();
  if (input.startsAt && Number.isNaN(start)) return err('Times are RFC 3339.', 'bad_time');
  if (input.endsAt && !(Date.parse(input.endsAt) > start)) return err('Pick an end after the start.', 'bad_end_time');
  if (input.repeat === 'PER_TRIGGER' && input.trigger !== 'RULES') return err('Only a campaign opened by trigger rules can be claimed once per platform linked.', 'bad_repeat');
  return null;
}
const apply = (c, input, keepStart) => Object.assign(c, {
  name: input.name.trim(), title: input.title.trim(), body: (input.body ?? '').trim() || null, trigger: input.trigger ?? 'EMOTE_IMPORT',
  reward: input.reward ?? 'SUBSCRIPTION_DAYS', trialDays: input.trialDays, autoRenew: input.trigger === 'PROVIDER_MOVE' || (input.reward === 'SUBSCRIPTION_TRIAL' && !!input.autoRenew),
  repeat: input.repeat ?? 'ONCE', enabled: !!input.enabled,
  startsAt: input.startsAt ? iso(Date.parse(input.startsAt)) : keepStart ?? iso(Date.now()), endsAt: input.endsAt ? iso(Date.parse(input.endsAt)) : null,
  note: (input.note ?? '').trim() || null, updatedAt: iso(Date.now()),
});

export function signedInCampaigns(op, body, v, ADMIN) {
  settle();
  giveOnImport();
  const need = () => (ADMIN ? null : err('Requires campaigns.manage.', 'forbidden'));
  switch (op) {
    case 'Campaigns':
      return need() ?? { data: { campaigns: [...CAMPAIGNS].sort((a, b) => b.createdAt.localeCompare(a.createdAt)).map(out) } };
    case 'CreateCampaign': {
      const denied = need() ?? check(v.input ?? {});
      if (denied) return denied;
      const c = campaign(seq++, { triggered: 412, createdAt: iso(Date.now()) });
      apply(c, v.input);
      CAMPAIGNS.push(c);
      return { data: { createCampaign: out(c) } };
    }
    case 'UpdateCampaign': {
      const denied = need();
      if (denied) return denied;
      const c = CAMPAIGNS.find((x) => x.id === v.id);
      if (!c) return err('Not found.', 'not_found');
      const bad = check(v.input ?? {});
      if (bad) return bad;
      apply(c, v.input, c.startsAt);
      return { data: { updateCampaign: out(c) } };
    }
    case 'DeleteCampaign': {
      const denied = need();
      if (denied) return denied;
      const i = CAMPAIGNS.findIndex((x) => x.id === v.id);
      if (i < 0) return { data: { deleteCampaign: false } };
      if (CAMPAIGNS[i].started > 0) return err('People have started claiming this campaign. Turn it off instead.', 'campaign_in_use');
      CAMPAIGNS.splice(i, 1);
      return { data: { deleteCampaign: true } };
    }
    case 'MyCampaignOffers':
      return { data: { myCampaignOffers: CAMPAIGNS.filter(offered).map(offerOut) } };
    case 'DismissCampaignOffer': {
      const c = CAMPAIGNS.find((x) => x.id === v.campaignId);
      if (!c) return err('Not found.', 'not_found');
      claimOf(c.id).dismissed = true;
      return { data: { dismissCampaignOffer: true } };
    }
    case 'ClaimCampaignOffer': {
      const c = CAMPAIGNS.find((x) => x.id === v.campaignId);
      if (!c) return err('Not found.', 'not_found');
      if (!active(c)) return err('This offer has ended.', 'campaign_ended');
      const k = claimOf(c.id);
      if (k.claimed) return err('You’ve got these days already.', 'campaign_claimed');
      if (!opened(c)) return err('This offer is for people who imported their emotes. Import yours first.', 'campaign_not_eligible');
      if (c.reward === 'SUBSCRIPTION_DAYS') {
        give(c);
        return { data: { claimCampaignOffer: { offer: offerOut(c), checkout: null } } };
      }
      k.started = true;
      k.checkouts += 1;
      c.started += k.checkouts === 1 ? 1 : 0;
      // Polar's trial covers the running time too (ADR 0085), so the first charge comes after both.
      const head = Math.max(0, Math.ceil(((Date.parse(trialStart(c) ?? '') || Date.now()) - Date.now()) / DAY));
      const claimed = () => { k.claimed = true; c.claimed += 1; };
      if (c.trigger === 'PROVIDER_MOVE' && canMoveNow()) beginMove(c.trialDays, claimed);
      else if (!trialPending()) beginTrial(c.trialDays + head, claimed, c.autoRenew);
      const checkout = { transactionId: `checkout_mock_campaign_${k.checkouts}`, checkoutUrl: PAY_PAGE, provider: PAYMENT_PROVIDER };
      return { data: { claimCampaignOffer: { offer: offerOut(c), checkout } } };
    }
    default:
      // Trigger rules (ADR 0060).
      return signedInCampaignRules(op, v, ADMIN, CAMPAIGNS);
  }
}

/** For the entitlement and audit mocks: who made the sample campaigns. */
export const CAMPAIGN_OWNER = ME_SUMMARY;
