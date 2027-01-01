// Mock API: subscriber rewards (ADR 0050). SAMPLE DATA ONLY: four steps over the sample badges and
// paints, a few finished runs and one failed, 1.234 running subscribers and 57 waiting. "Run now" and
// "Push now" open a run that finishes after about 5 seconds (MOCK_RUN_MS). Operations are answered by
// name (signed-in/index.mjs); everything here needs the mock's admin account.
// Drop windows (ADR 0056): the 1-month step ends at the end of this month (Europe/Berlin), and one
// earlier monthly set has ended already.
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

// Europe/Berlin wall clock (the scheduler's zone); the offset is read from Intl.
const wallParts = new Intl.DateTimeFormat('en-GB', { timeZone: 'Europe/Berlin', hourCycle: 'h23', year: 'numeric', month: '2-digit', day: '2-digit', hour: '2-digit', minute: '2-digit', second: '2-digit' });
const offsetAt = (ms) => {
  const o = {};
  for (const p of wallParts.formatToParts(new Date(ms))) if (p.type !== 'literal') o[p.type] = Number(p.value);
  return Date.UTC(o.year, o.month - 1, o.day, o.hour, o.minute, o.second) - Math.floor(ms / 1000) * 1000;
};
const berlinToUtc = (wallMs) => {
  const t = wallMs - offsetAt(wallMs);
  return wallMs - offsetAt(t);
};
/** The first instant of the month after the one `ms` falls in, Berlin time. */
const monthEnd = (ms) => {
  const day = new Date(ms + offsetAt(ms));
  return new Date(berlinToUtc(Date.UTC(day.getUTCFullYear(), day.getUTCMonth() + 1, 1))).toISOString();
};

const rewards = [
  { id: rid(1), minMonths: 0, note: 'Welcome gift', launchAt: null, launchedAt: '2026-12-03T10:00:00.000Z', endsAt: null, holders: 1234, waiting: 40, items: [item('BADGE', BADGES[0]), item('PAINT', PAINTS[1])] },
  { id: rid(2), minMonths: 1, note: 'December set', launchAt: null, launchedAt: '2026-12-01T00:00:00.000Z', endsAt: monthEnd(Date.now()), holders: 900, waiting: 17, items: [item('BADGE', BADGES[1])] },
  { id: rid(3), minMonths: 6, note: 'Half year', launchAt: '2026-12-24T11:00:00.000Z', launchedAt: null, endsAt: null, holders: 0, waiting: 0, items: [item('BADGE', BADGES[2]), item('PAINT', PAINTS[2])] },
  { id: rid(4), minMonths: 12, note: null, launchAt: null, launchedAt: null, endsAt: null, holders: 0, waiting: 0, items: [item('PAINT', PAINTS[3])] },
  { id: rid(5), minMonths: 1, note: 'November set', launchAt: null, launchedAt: '2026-11-01T00:00:00.000Z', endsAt: '2026-11-30T23:00:00.000Z', holders: 812, waiting: 0, items: BADGES[3] ? [item('BADGE', BADGES[3])] : [] },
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
// MOCK_LAUNCH_IN=<seconds>: a new every-subscriber step launches that long after the mock starts.
if (process.env.MOCK_LAUNCH_IN) rewards.push({ id: rid(6), minMonths: 0, note: 'New this month', launchAt: new Date(Date.now() + Number(process.env.MOCK_LAUNCH_IN) * 1000).toISOString(), launchedAt: null, endsAt: monthEnd(Date.now() + 86_400_000), holders: 0, waiting: 28, items: [item('PAINT', PAINTS[4] ?? PAINTS[3])] });
export const SUB_PERMS = process.env.MOCK_SUB_PERMS ?? '';
if (MODE === 'empty') rewards.length = 0;

const find = (list, id) => list.find((c) => c.id === id);
const badgeOf = (id) => find(BADGES, id);
const paintOf = (id) => find(PAINTS, id);
const itemOut = (i) => ({ hiddenInHub: false, ...i, badge: i.kind === 'BADGE' ? badgeOf(i.id) ?? null : null, paint: i.kind === 'PAINT' ? paintOf(i.id) ?? null : null });
const ended = (r) => !!r.endsAt && Date.parse(r.endsAt) <= Date.now();
// A scheduled step is live from its time on; the worker gives it within seconds (ADR 0114).
const launchDue = (r) => {
  if (!r.launchedAt && r.launchAt && Date.parse(r.launchAt) <= Date.now()) r.launchedAt = r.launchAt;
  return !!r.launchedAt;
};
const giving = (r) => launchDue(r) && !ended(r);
const changesIn = () => {
  const now = Date.now();
  const next = rewards.flatMap((r) => [!launchDue(r) && r.launchAt, (r.launchedAt || r.launchAt) && r.endsAt]).filter(Boolean).map(Date.parse).filter((t) => t > now && t - now <= 86_400_000);
  return next.length ? Math.floor((Math.min(...next) - now) / 1000) + 1 : null;
};
const stateOf = (r) => (launchDue(r), ended(r) && (r.launchedAt || Date.parse(r.endsAt) <= Date.now()) ? 'ENDED' : r.launchedAt ? 'LIVE' : r.launchAt ? 'SCHEDULED' : 'DRAFT');
const rewardOut = (r) => ({ id: r.id, minMonths: r.minMonths, note: r.note, state: stateOf(r), launchAt: r.launchAt, launchedAt: r.launchedAt, endsAt: r.endsAt,
  holders: r.holders, waiting: r.waiting, createdAt: '2026-12-01T09:00:00.000Z', updatedAt: '2026-12-03T09:00:00.000Z', items: r.items.map(itemOut) });
const runOut = (r) => ({ ...r });

// The next 01:00 or 13:00 Europe/Berlin after now.
const nextRunAt = () => {
  const now = Date.now();
  const day = new Date(now + offsetAt(now));
  for (let d = 0; d < 3; d++) for (const h of [1, 13]) {
    const wallMs = Date.UTC(day.getUTCFullYear(), day.getUTCMonth(), day.getUTCDate() + d, h);
    let t = wallMs - offsetAt(wallMs);
    t = wallMs - offsetAt(t);
    if (t > now) return new Date(t).toISOString();
  }
  return new Date(now + 43200_000).toISOString();
};
const totalWaiting = () => rewards.reduce((n, r) => n + (giving(r) ? r.waiting : 0), 0);

function finish(r) {
  const live = rewards.filter((x) => giving(x) && (!r.rewardId || x.id === r.rewardId));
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

// When a step starts giving: now for a launch now, its launch time when scheduled, else now.
const startOf = (input, before) => (input.launch === 'AT' ? Date.parse(input.launchAt) : before?.launchedAt && input.launch !== 'NOW' ? Date.parse(before.launchedAt) : Date.now());
// The end a step gets from the input: undefined keeps `before`'s, or an error.
function endOf(input, before) {
  const start = startOf(input, before);
  if (!input.end) return before?.endsAt ?? null;
  if (input.end === 'NONE') return null;
  if (input.end === 'NOW') return new Date().toISOString();
  const at = Date.parse(input.endsAt);
  if (!(at > Date.now()) || !(at > start)) return err('Pick an end in the future, after the start.', 'bad_end_time');
  return new Date(at).toISOString();
}

function check(input, before) {
  const months = input.minMonths;
  if (!Number.isInteger(months) || months < 0 || months > 1200) return err('Months are 0 to 1.200.', 'bad_months');
  const end = endOf(input, before);
  if (end?.errors) return end;
  // Only steps with no end are one per month count.
  if (end === null && rewards.some((r) => r !== before && r.minMonths === months && !r.endsAt)) return err('There is a step for that already.', 'months_taken');
  if (input.replacesId) {
    if (input.launch !== 'NOW' && input.launch !== 'AT') return err('A draft can’t replace a step. Launch it now or schedule it.', 'bad_replaces');
    if (!find(rewards, input.replacesId) || input.replacesId === before?.id) return err('Not found.', 'bad_replaces');
  }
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
  const start = startOf(input, r.launchedAt ? r : null);
  r.endsAt = endOf(input, r);
  if (input.replacesId) {
    const old = find(rewards, input.replacesId);
    if (old && (!old.endsAt || Date.parse(old.endsAt) > start)) old.endsAt = new Date(start).toISOString();
  }
  r.minMonths = input.minMonths;
  r.note = (input.note ?? '').trim() || null;
  r.items = (input.items ?? []).map((i) => ({ kind: i.kind, id: i.id, name: nameOf(i), hiddenInHub: r.items.some((x) => x.kind === i.kind && x.id === i.id && x.hiddenInHub) }));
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
      const live = [...new Set(rewards.filter(giving).map((r) => r.minMonths))].sort((a, b) => a - b);
      const months = 4;
      return { data: { mySubscriberProgress: { subscribed: false, months, steps: live, nextStep: live.find((s) => s > months) ?? null, totalDays: 0, currentCosmetics: [], reachedStep: null, reachedCosmetics: [], nextCosmetics: [], nextStepAt: null, reachedPending: 0, nextRunAt: nextRunAt(), changesInSeconds: changesIn() } } };
    }
    case 'HubProgress': {
      // The subscription page's read: months and days from the mock subscription (./subscription.mjs), every
      // step (launched or not, so the ladder has somewhere to go), and this month's cosmetics: the
      // every-subscriber step and the highest step reached.
      const f = progressFacts();
      const steps = [...new Set(rewards.filter((r) => !ended(r)).map((r) => r.minMonths))].sort((a, b) => a - b);
      const reached = rewards.filter((r) => giving(r) && r.minMonths <= f.months);
      const top = reached.filter((r) => r.minMonths > 0).sort((a, b) => b.minMonths - a.minMonths)[0];
      // Hidden items stay out of every hub list (the reward still gives them).
      const shown = (list) => list.flatMap((r) => r.items.filter((i) => !i.hiddenInHub).map(itemOut));
      const mine = f.subscribed ? shown([...reached.filter((r) => r.minMonths === 0), ...(top ? [top] : [])]) : [];
      const nextStep = steps.find((s) => s > f.months) ?? null;
      const reachedStep = [...steps].reverse().find((s) => s <= f.months) ?? null;
      const of = (step) => (step == null ? [] : shown(rewards.filter((r) => giving(r) && r.minMonths === step)));
      // When the time reaches the next step if the period runs on (its month counts: step N after N-1 months),
      // and how many of the reached step's cosmetics wait for the next run (MOCK_REACHED_PENDING).
      const left = nextStep == null || !f.subscribed ? null : Math.max(0, (nextStep - 1) * 30 - f.totalDays) * 86_400_000 - 5 * 3_600_000;
      const nextStepAt = left == null ? null : new Date(Date.now() + Math.max(0, left)).toISOString();
      const reachedPending = reachedStep == null ? 0 : Number(process.env.MOCK_REACHED_PENDING ?? 0);
      return { data: { mySubscriberProgress: { subscribed: f.subscribed, months: f.months, steps, nextStep, totalDays: f.totalDays, currentCosmetics: mine, reachedStep, reachedCosmetics: of(reachedStep), nextCosmetics: of(nextStep), nextStepAt, reachedPending, nextRunAt: nextRunAt(), changesInSeconds: changesIn() } } };
    }
    case 'CreateSubscriberReward': {
      const denied = need() ?? check(v.input);
      if (denied) return denied;
      const r = { id: rid(seq++), minMonths: 0, note: null, launchAt: null, launchedAt: null, endsAt: null, holders: 0, waiting: 0, items: [] };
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
      if (ended(r)) return err('This step has ended. Give it a new end first, or add a new step.', 'reward_ended');
      const started = start('PUSH', r.id);
      if (started.errors) return started;
      if (!r.launchedAt) Object.assign(r, { launchedAt: new Date().toISOString(), launchAt: null, waiting: Math.round(SUBSCRIBERS / (2 + r.minMonths)) });
      return { data: { pushSubscriberReward: runOut(started.run) } };
    }
    case 'EndSubscriberReward': {
      const denied = need();
      if (denied) return denied;
      const r = find(rewards, v.id);
      if (!r) return err('Not found.', 'not_found');
      if (!ended(r)) r.endsAt = new Date().toISOString();
      return { data: { endSubscriberReward: rewardOut(r) } };
    }
    case 'SetSubscriberRewardItemHidden': {
      const denied = need();
      if (denied) return denied;
      const r = find(rewards, v.rewardId);
      const i = r?.items.find((x) => x.kind === v.kind && x.id === v.cosmeticId);
      if (!i) return err('Not found.', 'not_found');
      i.hiddenInHub = !!v.hidden;
      return { data: { setSubscriberRewardItemHidden: rewardOut(r) } };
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
