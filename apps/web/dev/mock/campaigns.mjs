// Mock API: campaigns (ADR 0056). SAMPLE DATA ONLY: one running campaign ("imported emotes" gets a
// 30-day trial that doesn't renew), one draft and one that ended. Operations are answered by name
// (signed-in/index.mjs). Staff operations need the mock's admin account.
//
// Whether the signed-in account did the trigger: it imported at least one emote in this mock run
// (./imports.mjs), or MOCK_CAMPAIGN says where it starts:
//   eligible | pending (a checkout was started and not finished) | claimed | not_eligible | none (default)
// MOCK_CAMPAIGN_ABANDON=1: the first claim's checkout is never finished (as if the person backed out of
// Polar), so the offer reads PENDING; the next claim finishes after PADDLE_DELAY ms, as the webhook would.
// MOCK_CAMPAIGNS=off: no campaign runs.
import { signedInCampaignRules } from './campaign-rules.mjs';
import { ME_SUMMARY } from './config.mjs';
import { JOBS } from './imports.mjs';
import { err } from './sets.mjs';
import { beginTrial, settle, subscribedNow, trialPending } from './subscription.mjs';

const DAY = 86_400_000;
const iso = (ms) => new Date(ms).toISOString();
const START = (process.env.MOCK_CAMPAIGN ?? 'none').toLowerCase().replace('-', '_');
const ABANDON = process.env.MOCK_CAMPAIGN_ABANDON === '1';
const cid = (n) => `01JD8XCAMPAIGN${String(n).padStart(12, '0')}`;
let seq = 10;

const now = Date.now();
const campaign = (n, o) => ({
  id: cid(n), name: 'Campaign', title: 'Your first month is on us', body: null, trigger: 'EMOTE_IMPORT', reward: 'SUBSCRIPTION_TRIAL',
  trialDays: 30, autoRenew: false, enabled: true, startsAt: iso(now - 5 * DAY), endsAt: iso(now + 25 * DAY), note: null,
  triggered: 0, started: 0, claimed: 0, createdAt: iso(now - 6 * DAY), updatedAt: iso(now - 6 * DAY), ...o,
});
const CAMPAIGNS = process.env.MOCK_CAMPAIGNS === 'off' ? [] : [
  campaign(1, { name: 'Import trial, December', title: 'Your first month is on us', body: 'You brought your emotes over. Try everything a subscription gives, free for 30 days.', triggered: 412, started: 96, claimed: 71, note: 'Owner: push imports before the holidays' }),
  campaign(2, { name: 'Import trial, January', enabled: false, startsAt: iso(now + 26 * DAY), endsAt: iso(now + 57 * DAY), triggered: 412 }),
  campaign(3, { name: 'Import trial, pilot', startsAt: iso(now - 40 * DAY), endsAt: iso(now - 10 * DAY), trialDays: 14, triggered: 412, started: 30, claimed: 22, autoRenew: true }),
];

// The signed-in account's claim rows, by campaign: { dismissed, started, claimed, checkouts }.
const CLAIMS = new Map();
const claimOf = (id) => {
  if (!CLAIMS.has(id)) CLAIMS.set(id, { dismissed: false, started: false, claimed: false, checkouts: 0 });
  return CLAIMS.get(id);
};
if (START === 'pending' || START === 'claimed') for (const c of CAMPAIGNS) Object.assign(claimOf(c.id), { started: true, claimed: START === 'claimed', checkouts: 1 });

const active = (c) => c.enabled && Date.parse(c.startsAt) <= Date.now() && (!c.endsAt || Date.parse(c.endsAt) > Date.now());
const imported = () => JOBS.some((j) => j.items.some((i) => i.outcome === 'IMPORTED'));
const triggered = () => START !== 'none' || imported();
// The anti-abuse rule: an account that has or had a subscription (other than this campaign's own trial).
const hadSubscription = (c) => START === 'not_eligible' || (subscribedNow() && !claimOf(c.id).claimed);
const REASON = 'This offer is for accounts that haven’t had a subscription yet.';

const out = (c) => ({ ...c, active: active(c) });
function offerOut(c) {
  const k = claimOf(c.id);
  const state = k.claimed ? 'CLAIMED' : hadSubscription(c) ? 'NOT_ELIGIBLE' : k.started ? 'PENDING' : 'ELIGIBLE';
  return { campaignId: c.id, title: c.title, body: c.body, trigger: c.trigger, reward: c.reward, trialDays: c.trialDays, autoRenew: c.autoRenew,
    endsAt: c.endsAt, state, dismissed: k.dismissed, reason: state === 'NOT_ELIGIBLE' ? REASON : null };
}

function check(input) {
  const line = (s, max) => typeof s === 'string' && s.trim().length >= 1 && s.trim().length <= max;
  if (!line(input.name, 80)) return err('The name takes 1 to 80 characters.', 'bad_name');
  if (!line(input.title, 80)) return err('The headline takes 1 to 80 characters.', 'bad_title');
  if ((input.body ?? '').trim().length > 300) return err('The text takes 1 to 300 characters.', 'bad_body');
  if ((input.note ?? '').trim().length > 200) return err('The note takes 1 to 200 characters.', 'bad_note');
  if (!Number.isInteger(input.trialDays) || input.trialDays < 1 || input.trialDays > 1000) return err('A free trial is 1 to 1.000 days.', 'bad_days');
  const start = input.startsAt ? Date.parse(input.startsAt) : Date.now();
  if (input.startsAt && Number.isNaN(start)) return err('Times are RFC 3339.', 'bad_time');
  if (input.endsAt && !(Date.parse(input.endsAt) > start)) return err('Pick an end after the start.', 'bad_end_time');
  return null;
}
const apply = (c, input, keepStart) => Object.assign(c, {
  name: input.name.trim(), title: input.title.trim(), body: (input.body ?? '').trim() || null, trigger: input.trigger ?? 'EMOTE_IMPORT',
  trialDays: input.trialDays, autoRenew: !!input.autoRenew, enabled: !!input.enabled,
  startsAt: input.startsAt ? iso(Date.parse(input.startsAt)) : keepStart ?? iso(Date.now()), endsAt: input.endsAt ? iso(Date.parse(input.endsAt)) : null,
  note: (input.note ?? '').trim() || null, updatedAt: iso(Date.now()),
});

export function signedInCampaigns(op, body, v, ADMIN) {
  settle();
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
      return { data: { myCampaignOffers: triggered() ? CAMPAIGNS.filter(active).map(offerOut) : [] } };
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
      if (k.claimed) return err('You’ve claimed this offer already.', 'campaign_claimed');
      if (!triggered()) return err('This offer is for people who imported their emotes. Import yours first.', 'campaign_not_eligible');
      if (hadSubscription(c)) return err(REASON, 'campaign_not_eligible');
      k.started = true;
      k.checkouts += 1;
      c.started += k.checkouts === 1 ? 1 : 0;
      // The first checkout is abandoned when asked to; any other finishes after the webhook's delay.
      if (!(ABANDON && k.checkouts === 1) && !trialPending()) beginTrial(c.trialDays, () => { k.claimed = true; c.claimed += 1; }, c.autoRenew);
      return { data: { claimCampaignOffer: { transactionId: `checkout_mock_campaign_${k.checkouts}`, checkoutUrl: 'https://buy.polar.sh/mock-campaign-checkout', provider: 'polar' } } };
    }
    default:
      // Trigger rules (ADR 0060).
      return signedInCampaignRules(op, v, ADMIN, CAMPAIGNS);
  }
}

/** For the entitlement and audit mocks: who made the sample campaigns. */
export const CAMPAIGN_OWNER = ME_SUMMARY;
