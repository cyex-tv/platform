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

/** How a series reads one bucket: a flow sums its days, a total takes the last, a daily count averages. */
export type Reduce = 'sum' | 'last' | 'mean';

/** One series of a chart: the row field it reads, its name, how a bucket reduces it, its colour slot. */
export type Series<R> = { key: keyof R & string; label: string; how: Reduce; color: 1 | 2 | 3 };

export function reduce<T extends Row>(b: Bucket<T>, key: keyof T, how: Reduce, since?: string | null): number | null {
  if (how === 'sum') return sum(b.rows, key);
  if (how === 'last') return last(b.rows, key);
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
