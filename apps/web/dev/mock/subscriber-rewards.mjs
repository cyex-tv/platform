// Mock API: subscriber rewards (ADR 0050). SAMPLE DATA ONLY: four steps over the sample badges and
// paints, a few finished runs and one failed, 1.234 running subscribers and 57 waiting. "Run now" and
// "Push now" open a run that finishes after about 5 seconds (MOCK_RUN_MS). Operations are answered by
// name (signed-in/index.mjs); everything here needs the mock's admin account.
import { ME_SUMMARY } from './config.mjs';
import { BADGES, PAINTS } from './cosmetics.mjs';
import { err } from './sets.mjs';
import { progressFacts } from './subscription.mjs';

const SUBSCRIBERS = 1234;
const RUN_MS = Number(process.env.MOCK_RUN_MS ?? 5000);
const rid = (n) => `01JD8XSRW${String(n).padStart(17, '0')}`;
const runId = (n) => `01JD8XSRN${String(n).padStart(17, '0')}`;
let seq = 10;

const item = (kind, c) => ({ kind, id: c.id, name: c.name });
const rewards = [
  { id: rid(1), minMonths: 0, note: 'Welcome gift', launchAt: null, launchedAt: '2026-12-03T10:00:00.000Z', holders: 1234, waiting: 40, items: [item('BADGE', BADGES[0]), item('PAINT', PAINTS[1])] },
  { id: rid(2), minMonths: 1, note: null, launchAt: null, launchedAt: '2026-12-03T10:00:00.000Z', holders: 900, waiting: 17, items: [item('BADGE', BADGES[1])] },
  { id: rid(3), minMonths: 6, note: 'Half year', launchAt: '2026-12-24T11:00:00.000Z', launchedAt: null, holders: 0, waiting: 0, items: [item('BADGE', BADGES[2]), item('PAINT', PAINTS[2])] },
  { id: rid(4), minMonths: 12, note: null, launchAt: null, launchedAt: null, holders: 0, waiting: 0, items: [item('PAINT', PAINTS[3])] },
];
const run = (n, o) => ({ id: runId(n), trigger: 'SCHEDULE', state: 'DONE', rewardId: null, requestedBy: null, launched: 0, given: 0, accounts: 0, error: null, createdAt: '2026-12-03T10:00:00.000Z', startedAt: '2026-12-03T10:00:01.000Z', finishedAt: '2026-12-03T10:00:06.000Z', ...o });
const runs = [
  run(5, { createdAt: '2026-12-03T10:00:00.000Z', startedAt: '2026-12-03T10:00:01.000Z', finishedAt: '2026-12-03T10:00:07.000Z', launched: 2, given: 42, accounts: 31 }),
  run(4, { trigger: 'MANUAL', requestedBy: { id: ME_SUMMARY.id, displayName: ME_SUMMARY.displayName }, createdAt: '2026-12-02T22:10:00.000Z', startedAt: '2026-12-02T22:10:01.000Z', finishedAt: '2026-12-02T22:10:03.000Z' }),
  run(3, { state: 'FAILED', createdAt: '2026-12-02T10:00:00.000Z', startedAt: '2026-12-02T10:00:01.000Z', finishedAt: '2026-12-02T10:01:40.000Z', error: 'The database was busy. Nothing was given; the next run covers it.' }),
  run(2, { trigger: 'PUSH', rewardId: rid(2), requestedBy: { id: ME_SUMMARY.id, displayName: ME_SUMMARY.displayName }, createdAt: '2026-12-01T21:00:00.000Z', startedAt: '2026-12-01T21:00:01.000Z', finishedAt: '2026-12-01T21:00:04.000Z', given: 12, accounts: 12 }),
  run(1, { createdAt: '2026-12-01T10:00:00.000Z', given: 5, accounts: 5 }),
];
let open = null;

// Test switches for walking the page (restart the mock to change): MOCK_SUB=empty starts with no
// steps, MOCK_SUB=fail makes the board fail, MOCK_SUB_PERMS=rewards|run|none keeps only that permission.
const MODE = process.env.MOCK_SUB ?? '';
export const SUB_PERMS = process.env.MOCK_SUB_PERMS ?? '';
if (MODE === 'empty') rewards.length = 0;

const find = (list, id) => list.find((c) => c.id === id);
const badgeOf = (id) => find(BADGES, id);
const paintOf = (id) => find(PAINTS, id);
const itemOut = (i) => ({ ...i, badge: i.kind === 'BADGE' ? badgeOf(i.id) ?? null : null, paint: i.kind === 'PAINT' ? paintOf(i.id) ?? null : null });
const stateOf = (r) => (r.launchedAt ? 'LIVE' : r.launchAt ? 'SCHEDULED' : 'DRAFT');
const rewardOut = (r) => ({ id: r.id, minMonths: r.minMonths, note: r.note, state: stateOf(r), launchAt: r.launchAt, launchedAt: r.launchedAt,
  holders: r.holders, waiting: r.waiting, createdAt: '2026-12-01T09:00:00.000Z', updatedAt: '2026-12-03T09:00:00.000Z', items: r.items.map(itemOut) });
const runOut = (r) => ({ ...r });

// The next 00:00 or 12:00 Europe/Berlin after now (the EU clock rule is not needed here: the
// offset is read from Intl).
const wallParts = new Intl.DateTimeFormat('en-GB', { timeZone: 'Europe/Berlin', hourCycle: 'h23', year: 'numeric', month: '2-digit', day: '2-digit', hour: '2-digit', minute: '2-digit', second: '2-digit' });
const offsetAt = (ms) => {
  const o = {};
  for (const p of wallParts.formatToParts(new Date(ms))) if (p.type !== 'literal') o[p.type] = Number(p.value);
  return Date.UTC(o.year, o.month - 1, o.day, o.hour, o.minute, o.second) - Math.floor(ms / 1000) * 1000;
};
const nextRunAt = () => {
  const now = Date.now();
  const day = new Date(now + offsetAt(now));
  for (let d = 0; d < 3; d++) for (const h of [0, 12]) {
    const wallMs = Date.UTC(day.getUTCFullYear(), day.getUTCMonth(), day.getUTCDate() + d, h);
    let t = wallMs - offsetAt(wallMs);
    t = wallMs - offsetAt(t);
    if (t > now) return new Date(t).toISOString();
  }
  return new Date(now + 43200_000).toISOString();
};
const totalWaiting = () => rewards.reduce((n, r) => n + (r.launchedAt ? r.waiting : 0), 0);

function finish(r) {
  const live = rewards.filter((x) => x.launchedAt && (!r.rewardId || x.id === r.rewardId));
  const given = live.reduce((n, x) => n + x.waiting * x.items.length, 0);
  const accounts = live.reduce((n, x) => Math.max(n, x.waiting), 0);
  for (const x of live) { x.holders += x.waiting; x.waiting = 0; }
  Object.assign(r, { state: 'DONE', given, accounts, finishedAt: new Date().toISOString() });
  runs.unshift({ ...r });
  runs.length = Math.min(runs.length, 10);
  open = null;
}
function start(trigger, rewardId) {
  if (open) return err('A run is going right now.', 'reward_run_busy');
  const now = new Date().toISOString();
  const r = { id: runId(seq++), trigger, state: 'RUNNING', rewardId, requestedBy: { id: ME_SUMMARY.id, displayName: ME_SUMMARY.displayName }, launched: 0, given: 0, accounts: 0, error: null, createdAt: now, startedAt: now, finishedAt: null };
  open = r;
  setTimeout(() => open === r && finish(r), RUN_MS);
  return { run: r };
}

function check(input, before) {
  const months = input.minMonths;
  if (!Number.isInteger(months) || months < 0 || months > 1200) return err('Months are 0 to 1.200.', 'bad_months');
  if (rewards.some((r) => r !== before && r.minMonths === months)) return err('There is a step for that already.', 'months_taken');
  if ((input.note ?? '').trim().length > 200) return err('The note is up to 200 characters.', 'bad_note');
  const items = input.items ?? [];
  if (items.length > 20) return err('A step holds up to 20 cosmetics.', 'too_many');
  for (const i of items) {
    if (!(i.kind === 'BADGE' ? badgeOf(i.id) : paintOf(i.id))) return err('Not found.', 'not_found');
    if (rewards.some((r) => r !== before && r.items.some((x) => x.kind === i.kind && x.id === i.id))) return err('That cosmetic is in another reward.', 'cosmetic_in_reward');
  }
  if (input.launch === 'AT' && !(Date.parse(input.launchAt) > Date.now())) return err('Pick a time in the future.', 'bad_time');
  return null;
}
const nameOf = (i) => (i.kind === 'BADGE' ? badgeOf(i.id) : paintOf(i.id)).name;
const apply = (r, input) => {
  r.minMonths = input.minMonths;
  r.note = (input.note ?? '').trim() || null;
  r.items = (input.items ?? []).map((i) => ({ kind: i.kind, id: i.id, name: nameOf(i) }));
  if (input.launch === 'NOW') Object.assign(r, { launchedAt: new Date().toISOString(), launchAt: null, waiting: Math.round(SUBSCRIBERS / (2 + r.minMonths)) });
  else if (input.launch === 'AT') Object.assign(r, { launchAt: input.launchAt });
  else if (input.launch === 'DRAFT') r.launchAt = null;
};

export function signedInSubscriberRewards(op, body, v, ADMIN) {
  const rewardsOk = ADMIN && SUB_PERMS !== 'run' && SUB_PERMS !== 'none';
  const runOk = ADMIN && SUB_PERMS !== 'rewards' && SUB_PERMS !== 'none';
  const need = () => (rewardsOk ? null : err('Requires cosmetics.subscriber_rewards.', 'forbidden'));
  const needRun = () => (runOk ? null : err('Requires cosmetics.subscriber_run.', 'forbidden'));
  switch (op) {
    case 'SubscriberRewards':
      if (MODE === 'fail') return err('The database is not answering.', 'internal');
      return (rewardsOk || runOk ? null : need()) ?? { data: { subscriberRewards: { rewards: [...rewards].sort((a, b) => a.minMonths - b.minMonths).map(rewardOut), subscribers: SUBSCRIBERS, waiting: totalWaiting(), nextRunAt: nextRunAt(), openRun: open ? runOut(open) : null, runs: runs.map(runOut) } } };
    case 'SubscriberRewardPreview': {
      const denied = need();
      if (denied) return denied;
      const n = (v.items ?? []).length;
      return { data: { subscriberRewardPreview: { accounts: n ? Math.round(SUBSCRIBERS / (1 + v.minMonths)) : 0, cosmetics: n ? n : 0 } } };
    }
    case 'MySubscriberProgress': {
      const live = rewards.filter((r) => r.launchedAt).map((r) => r.minMonths).sort((a, b) => a - b);
      const months = 4;
      return { data: { mySubscriberProgress: { subscribed: false, months, steps: live, nextStep: live.find((s) => s > months) ?? null } } };
    }
    case 'HubProgress': {
      // The subscription page's read: months and days from the mock subscription (./subscription.mjs), every
      // step (launched or not, so the ladder has somewhere to go), and this month's cosmetics: the
      // every-subscriber step and the highest step reached.
      const f = progressFacts();
      const steps = [...new Set(rewards.map((r) => r.minMonths))].sort((a, b) => a - b);
      const reached = rewards.filter((r) => r.minMonths <= f.months);
      const top = reached.filter((r) => r.minMonths > 0).sort((a, b) => b.minMonths - a.minMonths)[0];
      const mine = f.subscribed ? [...reached.filter((r) => r.minMonths === 0), ...(top ? [top] : [])].flatMap((r) => r.items.map(itemOut)) : [];
      return { data: { mySubscriberProgress: { subscribed: f.subscribed, months: f.months, steps, nextStep: steps.find((s) => s > f.months) ?? null, totalDays: f.totalDays, currentCosmetics: mine } } };
    }
    case 'CreateSubscriberReward': {
      const denied = need() ?? check(v.input);
      if (denied) return denied;
      const r = { id: rid(seq++), minMonths: 0, note: null, launchAt: null, launchedAt: null, holders: 0, waiting: 0, items: [] };
      apply(r, v.input);
      rewards.push(r);
      return { data: { createSubscriberReward: rewardOut(r) } };
    }
    case 'UpdateSubscriberReward': {
      const denied = need();
      if (denied) return denied;
      const r = find(rewards, v.id);
      if (!r) return err('Not found.', 'not_found');
      const bad = check(v.input, r);
      if (bad) return bad;
      if (r.launchedAt && (v.input.launch === 'DRAFT' || v.input.launch === 'AT')) return err('A live reward can’t go back.', 'reward_launched');
      apply(r, v.input);
      return { data: { updateSubscriberReward: rewardOut(r) } };
    }
    case 'DeleteSubscriberReward': {
      const denied = need();
      if (denied) return denied;
      const i = rewards.findIndex((r) => r.id === v.id);
      if (i >= 0) rewards.splice(i, 1);
      return { data: { deleteSubscriberReward: i >= 0 } };
    }
    case 'PushSubscriberReward': {
      const denied = needRun() ?? (find(rewards, v.id)?.launchedAt ? null : need());
      if (denied) return denied;
      const r = find(rewards, v.id);
      if (!r) return err('Not found.', 'not_found');
      const started = start('PUSH', r.id);
      if (started.errors) return started;
      if (!r.launchedAt) Object.assign(r, { launchedAt: new Date().toISOString(), launchAt: null, waiting: Math.round(SUBSCRIBERS / (2 + r.minMonths)) });
      return { data: { pushSubscriberReward: runOut(started.run) } };
    }
    case 'RunSubscriberRewards': {
      const denied = needRun();
      if (denied) return denied;
      const started = start('MANUAL', null);
      return started.errors ? started : { data: { runSubscriberRewards: runOut(started.run) } };
    }
    default:
      return null;
  }
}

/** The step a cosmetic sits in (for the entitlement mock): `BADGE`/`PAINT` and id. */
export const rewardOfCosmetic = (kind, id) => rewards.find((r) => r.items.some((i) => i.kind === kind && i.id === id)) ?? null;
