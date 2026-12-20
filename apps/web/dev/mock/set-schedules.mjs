// Mock API: channel set schedules (ADR 0065). Times are worked out in the mock's own time zone
// (the dev machine's, the browser's too), which is close enough to walk every state of the block.
import { findSet, err } from './sets.mjs';

const SCHEDULES = new Map(); // channel key -> schedules
const STATE = new Map(); // channel key -> { runningId, normal }
let seq = 0;

const DAY = 86_400_000;
const keyOf = (c) => `${c.platform}:${c.platformChannelId}`;
const minutes = (t) => {
  const [h, m] = String(t ?? '').split(':').map(Number);
  return Number.isInteger(h) && Number.isInteger(m) && h >= 0 && h < 24 && m >= 0 && m < 60 ? h * 60 + m : null;
};
const fromLocal = (s) => {
  const t = Date.parse(s ?? '');
  return Number.isFinite(t) ? t : null;
};

// The windows of a schedule from a day before `from` to `to` (ms), as [start, end].
function windows(s, from, to) {
  if (s.kind === 'ONCE') {
    const a = Date.parse(s.startsAt), b = Date.parse(s.endsAt);
    return a < to && b > from ? [[a, b]] : [];
  }
  const out = [];
  const start = minutes(s.startTime), end = minutes(s.endTime);
  const day = new Date(from - DAY);
  day.setHours(0, 0, 0, 0);
  for (let t = day.getTime(); t <= to; t += DAY) {
    const d = new Date(t);
    const iso = ((d.getDay() + 6) % 7) + 1;
    if (!s.days.includes(iso)) continue;
    const a = new Date(d.getFullYear(), d.getMonth(), d.getDate(), Math.floor(start / 60), start % 60).getTime();
    const e = new Date(d.getFullYear(), d.getMonth(), d.getDate() + (end <= start ? 1 : 0), Math.floor(end / 60), end % 60).getTime();
    if (a < to && e > from) out.push([a, e]);
  }
  return out;
}

function sentence(s) {
  if (s.kind === 'ONCE') return `${s.setName}, ${new Date(s.startsAt).toLocaleString('sv').slice(0, 16).replace(/-/g, '/')} until ${new Date(s.endsAt).toLocaleString('sv').slice(0, 16).replace(/-/g, '/')}`;
  const names = ['Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat', 'Sun'];
  const k = [...s.days].sort().join('');
  const days = k === '1234567' ? 'every day' : k === '12345' ? 'on weekdays' : k === '67' ? 'on weekends' : `on ${s.days.map((d) => names[d - 1]).join(', ')}`;
  return `${s.setName}, ${days} ${s.startTime}-${s.endTime}`;
}

// Applies the schedules to channel `c` now and answers the block's shape.
export function schedulesOf(c) {
  const key = keyOf(c);
  const now = Date.now();
  const list = (SCHEDULES.get(key) ?? []).filter((s) => s.kind !== 'ONCE' || Date.parse(s.endsAt) > now);
  SCHEDULES.set(key, list);
  const state = STATE.get(key) ?? { runningId: null, from: null, normal: null };
  let running = null;
  for (const s of list) for (const [a, b] of windows(s, now, now + 1)) if (a <= now && now < b) running = { s, a, b };
  if (running && (state.runningId !== running.s.id || state.from !== running.a)) {
    if (!state.runningId) state.normal = c.activeSetId ?? null;
    state.runningId = running.s.id;
    state.from = running.a;
    c.activeSetId = running.s.setId;
  } else if (!running && state.runningId) {
    c.activeSetId = state.normal;
    state.runningId = null;
    state.from = null;
  }
  STATE.set(key, state);
  let next = null;
  for (const s of list)
    for (const [a] of windows(s, now, now + 8 * DAY)) if (a > now && (!next || a < next.at)) next = { at: a, starts: true, setId: s.setId };
  // The running window's end, unless a hand pick made it change nothing.
  const inCharge = running && c.activeSetId === running.s.setId;
  if (running && state.normal !== (c.activeSetId ?? null) && (!next || running.b < next.at)) next = { at: running.b, starts: false, setId: state.normal };
  const name = (id) => (id ? (findSet(id)?.name ?? null) : null);
  return {
    schedules: list.map(({ id, setId, setName, kind, timeZone, startsAt, endsAt, days, startTime, endTime }) => ({ id, setId, setName, kind, timeZone, startsAt, endsAt, days, startTime, endTime })),
    activeSetId: c.activeSetId ?? null,
    activeSetName: name(c.activeSetId),
    returnSetId: running ? state.normal : null,
    runningId: inCharge ? running.s.id : null,
    next: next ? { at: new Date(next.at).toISOString(), starts: next.starts, setId: next.setId ?? null, setName: name(next.setId) } : null,
  };
}

export function addSchedule(c, input) {
  const set = findSet(input.setId);
  if (!set || set.kind !== 'CHANNEL' || set.owner?.id !== c.account.id) return err('Pick one of the channel’s own sets.', 'invalid_active_set');
  const list = SCHEDULES.get(keyOf(c)) ?? [];
  if (list.length >= 10) return err('A channel can have up to 10 schedules. Remove one first.', 'bad_schedule');
  const s = { id: `01JDSCHED${String(++seq).padStart(17, '0')}`, setId: set.id, setName: set.name, kind: input.kind, timeZone: input.timeZone, startsAt: null, endsAt: null, days: [], startTime: null, endTime: null };
  if (input.kind === 'WEEKLY') {
    const days = [...new Set(input.days ?? [])].filter((d) => d >= 1 && d <= 7).sort();
    if (!days.length) return err('Pick at least one day.', 'bad_schedule');
    const a = minutes(input.startTime), b = minutes(input.endTime);
    if (a === null || b === null) return err('Pick a start time.', 'bad_schedule');
    if (a === b) return err('Start and end can’t be the same time.', 'bad_schedule');
    Object.assign(s, { days, startTime: input.startTime, endTime: input.endTime });
  } else {
    const a = fromLocal(input.startsAt), b = fromLocal(input.endsAt);
    if (a === null || b === null) return err('Pick a start date and time.', 'bad_schedule');
    if (b <= a) return err('The end must come after the start.', 'bad_schedule');
    if (b <= Date.now()) return err('That time is already over.', 'bad_schedule');
    if (b - a > 31 * DAY) return err('A one-off switch can last at most 31 days. For longer, pick the set by hand.', 'bad_schedule');
    Object.assign(s, { startsAt: new Date(a).toISOString(), endsAt: new Date(b).toISOString() });
  }
  const from = Date.now(), to = from + 372 * DAY;
  for (const o of list) {
    const ws = windows(o, from, Math.max(to, o.endsAt ? Date.parse(o.endsAt) : 0));
    for (const [a, b] of windows(s, from, to)) {
      const hit = ws.find(([x, y]) => a < y && x < b);
      if (hit) {
        const at = new Date(Math.max(a, hit[0], from)).toLocaleString('sv').slice(0, 16).replace(/-/g, '/');
        return err(`This overlaps “${sentence(o)}” on ${at}. Change the times or remove that schedule first.`, 'schedule_overlap');
      }
    }
  }
  SCHEDULES.set(keyOf(c), [...list, s]);
  return null;
}

export function removeSchedule(c, id) {
  const list = SCHEDULES.get(keyOf(c)) ?? [];
  if (!list.some((s) => s.id === id)) return err('Not found.', 'not_found');
  SCHEDULES.set(keyOf(c), list.filter((s) => s.id !== id));
  return null;
}

// A hand pick (UpdateChannel): while a window runs, the picked set is the one to go back to.
export function handPick(c, setId) {
  const state = STATE.get(keyOf(c));
  if (state?.runningId) state.normal = setId ?? null;
}
