// The statistics page (ADR 0072): ranges, buckets for the charts, sums and the change against the
// period before. Days come from the API as `2026-12-14` (Berlin calendar days) and are shown the
// cyex way, `2026/12/14`.
import { count } from '$lib/format';

export const RANGES = [
  { value: '7', label: 'Week' },
  { value: '30', label: 'Month' },
  { value: '90', label: 'Quarter' },
  { value: '365', label: 'Year' },
  { value: '0', label: 'All' },
] as const;
export type RangeValue = (typeof RANGES)[number]['value'];
export const DEFAULT_RANGE: RangeValue = '30';

/** The range in the address (`?days=`), the default for anything else. */
export function parseRange(raw: string | null | undefined): RangeValue {
  return RANGES.some((r) => r.value === raw) ? (raw as RangeValue) : DEFAULT_RANGE;
}

/** `2026-12-14` → `2026/12/14`. */
export const dayText = (day: string): string => day.replaceAll('-', '/');

/** What a period is called in "vs previous …". */
export function periodName(range: RangeValue): string {
  return range === '0' ? '' : `previous ${range === '7' ? '7' : range} days`;
}

export type Row = Record<string, number | string> & { day: string };

/** The sum of `key` over `rows`. */
export function sum<T extends Row>(rows: T[], key: keyof T): number {
  return rows.reduce((n, r) => n + Number(r[key] ?? 0), 0);
}

/** The value of `key` on the last row (a total at the end of the period); 0 for none. */
export function last<T extends Row>(rows: T[], key: keyof T): number {
  return rows.length ? Number(rows[rows.length - 1][key] ?? 0) : 0;
}

/** The mean of `key` over the rows from `since` on (a day, or null for none counted yet). */
export function average<T extends Row>(rows: T[], key: keyof T, since: string | null | undefined): number | null {
  if (!since) return null;
  const counted = rows.filter((r) => r.day >= since);
  return counted.length ? sum(counted, key) / counted.length : null;
}

/** The change from `before` to `now` in percent, or null when there is nothing to compare with. */
export function change(now: number | null, before: number | null): number | null {
  if (now === null || before === null || before === 0) return null;
  return ((now - before) / before) * 100;
}

/** `12.4` → `+12%`, `-0.4` → `0%`, `1500` → `+1.500%`. */
export function changeText(pct: number): string {
  const r = Math.round(pct);
  if (r === 0) return '0%';
  return `${r > 0 ? '+' : '-'}${count(Math.abs(r))}%`;
}

export type BucketSize = 'day' | 'week' | 'month';

/** Days for up to 120 points, weeks up to about two years, months past that. */
export function bucketSize(days: number): BucketSize {
  if (days <= 120) return 'day';
  if (days <= 800) return 'week';
  return 'month';
}

export type Bucket<T extends Row> = { label: string; rows: T[] };

/** Monday of the week `day` is in, as `2026-12-14`. */
function weekOf(day: string): string {
  const d = new Date(`${day}T12:00:00Z`);
  const back = (d.getUTCDay() + 6) % 7;
  d.setUTCDate(d.getUTCDate() - back);
  return d.toISOString().slice(0, 10);
}

/** The rows grouped by day, week (from Monday) or month, oldest first. */
export function buckets<T extends Row>(rows: T[], size: BucketSize): Bucket<T>[] {
  const out: Bucket<T>[] = [];
  let key = '';
  for (const r of rows) {
    const k = size === 'day' ? r.day : size === 'week' ? weekOf(r.day) : r.day.slice(0, 7);
    if (k !== key || !out.length) {
      key = k;
      const label = size === 'day' ? dayText(r.day) : size === 'week' ? `Week of ${dayText(r.day)}` : r.day.slice(0, 7).replace('-', '/');
      out.push({ label, rows: [] });
    }
    out[out.length - 1].rows.push(r);
  }
  return out;
}

/** How a series reads one bucket: a flow sums its days, a total takes the last, a daily count averages, a daily peak takes the highest. */
export type Reduce = 'sum' | 'last' | 'mean' | 'max';

/** One series of a chart: the row field it reads, its name, how a bucket reduces it, its colour slot. */
export type Series<R> = { key: keyof R & string; label: string; how: Reduce; color: 1 | 2 | 3 };

export function reduce<T extends Row>(b: Bucket<T>, key: keyof T, how: Reduce, since?: string | null): number | null {
  if (how === 'sum') return sum(b.rows, key);
  if (how === 'last') return last(b.rows, key);
  if (how === 'max') return b.rows.length ? Math.max(...b.rows.map((r) => Number(r[key] ?? 0))) : null;
  const counted = since ? b.rows.filter((r) => r.day >= since) : [];
  return counted.length ? sum(counted, key) / counted.length : null;
}

/**
 * Clean ticks (about three steps) from `min` (0 by default) to a round top over `max`. A total
 * that only grows (users, live emotes) reads better from near its lowest value than from 0.
 */
export function axis(max: number, min = 0): number[] {
  if (!(max > min)) return max > 0 ? axis(max) : [0, 1];
  const raw = (max - min) / 3;
  const mag = 10 ** Math.floor(Math.log10(raw));
  const step = [1, 2, 2.5, 5, 10].map((m) => m * mag).find((s) => s >= raw) ?? 10 * mag;
  const lo = Math.max(0, Math.floor(min / step) * step);
  const top = Math.ceil(max / step) * step;
  const ticks: number[] = [];
  for (let v = lo; v <= top + step / 2; v += step) ticks.push(Math.round(v * 1000) / 1000);
  return ticks;
}

/** Cents as `1.234,56 EUR` (the cyex number format, the currency code after). */
export function money(cents: number, currency: string): string {
  const neg = cents < 0;
  const abs = Math.abs(Math.round(cents));
  return `${neg ? '-' : ''}${count(Math.floor(abs / 100))},${String(abs % 100).padStart(2, '0')} ${currency}`;
}

/** A share as whole percent, `0,31` → `31%`; a dash for none. */
export function percentText(share: number | null): string {
  return share === null ? '–' : `${count(Math.round(share * 100))}%`;
}

/** `n` out of `of` as a share, or null without a base. */
export function ratio(n: number, of: number): number | null {
  return of > 0 ? n / of : null;
}

/** Minutes as `45 min`, `3,5 h` or `2,1 days`; a dash for none (nothing was reviewed). */
export function durationText(minutes: number | null): string {
  if (minutes === null || !(minutes > 0)) return '–';
  const one = (v: number) => (Math.round(v * 10) / 10).toString().replace('.', ',').replace(/,0$/, '');
  if (minutes < 60) return `${count(Math.round(minutes))} min`;
  if (minutes < 60 * 48) return `${one(minutes / 60)} h`;
  return `${one(minutes / 1440)} days`;
}

/** `2026-12-14` plus `n` days (Berlin days are plain calendar dates). */
export function addDays(day: string, n: number): string {
  const d = new Date(`${day}T12:00:00Z`);
  d.setUTCDate(d.getUTCDate() + n);
  return d.toISOString().slice(0, 10);
}

/** The new-user numbers of one signup day (`InsightDay`). */
export type CohortDay = {
  day: string;
  cohortSize: number;
  cohortLinked: number;
  cohortEmoted: number;
  cohortBack7: number;
  cohortBack30: number;
};

/** A signup week (or month) of the funnel; returns are shares of the accounts old enough to have had the window. */
export type CohortRow = { label: string; size: number; linked: number; emoted: number; back7: number | null; back30: number | null };

/**
 * The funnel by signup week (months for a long range): accounts made, and how many linked a channel,
 * put an emote in a set, and came back within 7 and 30 days. A return share only counts the days
 * whose window is over by `to` (a day made 3 days ago can't have had 7) and that were made after
 * returns were first noticed (`returnsSince`); none of those: null.
 */
export function cohortRows<T extends CohortDay>(days: T[], size: BucketSize, to: string, returnsSince: string | null): CohortRow[] {
  const rows = days as unknown as (T & Row)[];
  return buckets(rows, size === 'day' ? 'week' : size).map((b) => {
    const back = (key: 'cohortBack7' | 'cohortBack30', window: number) => {
      const mature = returnsSince ? b.rows.filter((r) => r.day >= returnsSince && r.day <= addDays(to, -window)) : [];
      const base = sum(mature, 'cohortSize');
      return base > 0 ? sum(mature, key) / base : null;
    };
    return {
      label: b.label,
      size: sum(b.rows, 'cohortSize'),
      linked: sum(b.rows, 'cohortLinked'),
      emoted: sum(b.rows, 'cohortEmoted'),
      back7: back('cohortBack7', 7),
      back30: back('cohortBack30', 30),
    };
  });
}
