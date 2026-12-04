// Subscriber rewards (ADR 0050), the plain parts: how a step reads, Europe/Berlin times (the runs and
// launch times are in Berlin), the words for the API's error codes, and which cosmetic sits in which step.
import { count, pad } from '$lib/format';

export type Kind = 'BADGE' | 'PAINT';
export type RewardState = 'DRAFT' | 'SCHEDULED' | 'LIVE';
export type Launch = 'DRAFT' | 'NOW' | 'AT';

/** The quick picks in the step dialog. */
export const QUICK_MONTHS = [1, 3, 6, 12, 24];
export const MAX_MONTHS = 1200;
export const MAX_ITEMS = 20;
export const NOTE_MAX = 200;
export const BERLIN = 'Europe/Berlin';

/** `0` → Every subscriber, `1` → 1 month, `3` → 3 months. */
export function stepLabel(months: number): string {
  if (months <= 0) return 'Every subscriber';
  return months === 1 ? '1 month' : `${count(months)} months`;
}

/** The step inside a sentence: "the 6 months reward", "the every-subscriber reward". */
export function rewardPhrase(months: number): string {
  return months <= 0 ? 'the every-subscriber reward' : `the ${months === 1 ? '1 month' : `${count(months)} months`} reward`;
}

/** "Given to every subscriber" / "Given to subscribers from 6 months", for a cosmetic's own page. */
export function givenLine(months: number): string {
  return months <= 0 ? 'Given to every subscriber' : `Given to subscribers from ${months === 1 ? '1 month' : `${count(months)} months`}`;
}

/** The address of a step on the Subscribers page. */
export const stepHref = (id: string) => `/admin/cosmetics/subscribers?step=${encodeURIComponent(id)}`;

/** "Given by the 6 months reward at 7 months" for a grant a reward made; null for any other grant. */
export function rewardNote(g: { rewardMonths?: number | null; months?: number | null }): string | null {
  if (g.rewardMonths == null) return null;
  const at = g.months == null ? '' : ` at ${g.months === 1 ? '1 month' : `${count(g.months)} months`}`;
  return `Given by ${rewardPhrase(g.rewardMonths)}${at}`;
}

export const plural = (n: number, one: string, many: string) => `${count(n)} ${n === 1 ? one : many}`;

const MESSAGES: Record<string, string> = {
  months_taken: 'There is a step for that number of months already. Edit that one, or pick another number.',
  cosmetic_in_reward: 'One of these is in another step already. Take it out there first, or leave it out here.',
  reward_launched: 'This step is live and can’t go back to a draft. Change what it gives, or remove it.',
  reward_run_busy: 'A run is going right now. Wait until it ends, then try again.',
  bad_months: 'Enter a number of months from 1 to 1.200, or pick every subscriber.',
  bad_time: 'Pick a time in the future.',
  bad_note: 'The note is up to 200 characters.',
  too_many: 'A step holds up to 20 cosmetics. Take some out.',
  not_found: 'That step is gone. Reload the page to see what is there now.',
  forbidden: 'You don’t have the permission for this.',
};

/** What went wrong, in words: the codes of the reward operations, then the server's own message. */
export function rewardMessage(err: unknown): string {
  const code = (err as { code?: unknown } | null)?.code;
  if (!(err instanceof Error) || typeof code !== 'string') return 'Something went wrong. Nothing was changed.';
  return MESSAGES[code] ?? err.message;
}

// ---- Europe/Berlin ---------------------------------------------------------------------------

const parts = new Intl.DateTimeFormat('en-GB', { timeZone: BERLIN, hourCycle: 'h23', year: 'numeric', month: '2-digit', day: '2-digit', hour: '2-digit', minute: '2-digit', second: '2-digit' });

function wall(ms: number): { y: number; mo: number; d: number; h: number; mi: number; s: number } {
  const o: Record<string, number> = {};
  for (const p of parts.formatToParts(new Date(ms))) if (p.type !== 'literal') o[p.type] = Number(p.value);
  return { y: o.year, mo: o.month, d: o.day, h: o.hour, mi: o.minute, s: o.second };
}

/** Berlin's offset from UTC at an instant, in ms (3.600.000 in winter, 7.200.000 in summer). */
export function berlinOffset(ms: number): number {
  const w = wall(ms);
  return Date.UTC(w.y, w.mo - 1, w.d, w.h, w.mi, w.s) - Math.floor(ms / 1000) * 1000;
}

/** An RFC 3339 time as a `datetime-local` value in Berlin wall time (`2026-12-24T12:00`), or ''. */
export function toBerlinInput(iso: string | null | undefined): string {
  const ms = iso ? Date.parse(iso) : NaN;
  if (Number.isNaN(ms)) return '';
  const w = wall(ms);
  return `${w.y}-${pad(w.mo)}-${pad(w.d)}T${pad(w.h)}:${pad(w.mi)}`;
}

/** A Berlin wall time (`2026-12-24T12:00`) as an RFC 3339 instant, across both clock changes; null when it isn't a time. */
export function fromBerlinInput(value: string): string | null {
  const m = /^(\d{4})-(\d{2})-(\d{2})T(\d{2}):(\d{2})$/.exec(value);
  if (!m) return null;
  const [y, mo, d, h, mi] = m.slice(1).map(Number);
  const asUtc = Date.UTC(y, mo - 1, d, h, mi);
  if (Number.isNaN(asUtc)) return null;
  // The offset at the guess, then at the answer: the second pass settles the hours near a change.
  let t = asUtc - berlinOffset(asUtc);
  t = asUtc - berlinOffset(t);
  return new Date(t).toISOString();
}

/** `2026/12/24 12:00` in Berlin wall time. */
export function berlinDateTime(iso: string): string {
  const v = toBerlinInput(iso);
  return v ? `${v.slice(0, 10).replaceAll('-', '/')} ${v.slice(11)}` : '';
}

/** `2026/12/03` in Berlin wall time. */
export function berlinDate(iso: string): string {
  return berlinDateTime(iso).slice(0, 10);
}

/** `12:00` in Berlin wall time. */
export function berlinClock(iso: string): string {
  return toBerlinInput(iso).slice(11);
}

/** "3 h 12 min", "12 min", "under a minute" until `iso` from `now`. */
export function untilText(iso: string, now: number): string {
  const min = Math.max(0, Math.ceil((Date.parse(iso) - now) / 60000));
  if (min < 1) return 'under a minute';
  const h = Math.floor(min / 60);
  const d = Math.floor(h / 24);
  if (d >= 1) return `${d} d ${h % 24} h`;
  return h ? `${h} h ${min % 60} min` : `${min} min`;
}

// ---- Reading the board -----------------------------------------------------------------------

type PillReward = { state: RewardState; launchAt: string | null; launchedAt: string | null };

/** The state pill's words: Draft, Launches 2026/12/24 12:00, Live since 2026/12/03. */
export function pillText(r: PillReward): string {
  if (r.state === 'LIVE') return r.launchedAt ? `Live since ${berlinDate(r.launchedAt)}` : 'Live';
  if (r.state === 'SCHEDULED' && r.launchAt) return `Launches ${berlinDateTime(r.launchAt)}`;
  return 'Draft';
}

type RunLike = { state: string; given: number; accounts: number; finishedAt: string | null; createdAt: string };

/** The newest run that ended, for the summary strip. */
export function lastRun<T extends RunLike>(runs: T[]): T | null {
  return runs.find((r) => r.state === 'DONE' || r.state === 'FAILED') ?? null;
}

/** "gave 42 cosmetics to 31 accounts", "nothing pending", "failed". */
export function runResult(r: Pick<RunLike, 'state' | 'given' | 'accounts'>): string {
  if (r.state === 'FAILED') return 'failed';
  return r.given > 0 ? `gave ${plural(r.given, 'cosmetic', 'cosmetics')} to ${plural(r.accounts, 'account', 'accounts')}` : 'nothing pending';
}

/** How long a run took: "5 s", "2 min 10 s"; '' while it has no end. */
export function duration(startedAt: string | null, finishedAt: string | null): string {
  if (!startedAt || !finishedAt) return '';
  const s = Math.max(0, Math.round((Date.parse(finishedAt) - Date.parse(startedAt)) / 1000));
  return s < 60 ? `${s} s` : `${Math.floor(s / 60)} min ${s % 60} s`;
}

export type Item = { kind: Kind; id: string };
export const itemKey = (i: Item) => `${i.kind}:${i.id}`;

/** Which step holds each cosmetic (`BADGE:id`), leaving out `except` (the step being edited). */
export function holders<R extends { id: string; minMonths: number; items: Item[] }>(rewards: R[], except: string | null = null): Map<string, R> {
  const m = new Map<string, R>();
  for (const r of rewards) if (r.id !== except) for (const i of r.items) m.set(itemKey(i), r);
  return m;
}

/** The sentence under the step dialog: what saving will do. `null` numbers show as a dash. */
export function consequence(launch: Launch, live: boolean, preview: { accounts: number; cosmetics: number } | null, empty: boolean): string {
  if (!live && launch === 'DRAFT') return 'Draft: gives nothing until launched';
  if (empty) return 'Pick at least one cosmetic.';
  const gives = `Gives ${preview ? plural(preview.cosmetics, 'cosmetic', 'cosmetics') : '– cosmetics'} to ${preview ? plural(preview.accounts, 'subscriber', 'subscribers') : '– subscribers'}`;
  return !live && launch === 'AT' ? `${gives} when it launches` : `${gives} at the next run`;
}

/** "Subscribed for 4 months in total · next reward at 6 months"; null when no step is launched. */
export function progressLine(p: { months: number; steps: number[]; nextStep: number | null }): string | null {
  if (!p.steps.length) return null;
  const total = p.months < 1 ? 'less than a month' : p.months === 1 ? '1 month' : `${count(p.months)} months`;
  const next = p.nextStep == null ? '' : ` · next reward at ${p.nextStep === 1 ? '1 month' : `${count(p.nextStep)} months`}`;
  return `Subscribed for ${total} in total${next}`;
}
