// The date helpers behind DatePicker and DateInput. Values are the strings the native inputs used:
// `YYYY-MM-DD` for a day, `YYYY-MM-DDTHH:mm` for a local date and time. What people see and type is
// the cyex format, `2026/12/22` and `2026/12/22 14:30` (24-hour). Day arithmetic runs in UTC so a
// daylight-saving change can't shift a day.

export type DateKind = 'date' | 'datetime';

export const MONTHS = ['January', 'February', 'March', 'April', 'May', 'June', 'July', 'August', 'September', 'October', 'November', 'December'];
/** Monday first: cyex is European. */
export const WEEKDAYS = [
  { short: 'Mo', long: 'Monday' },
  { short: 'Tu', long: 'Tuesday' },
  { short: 'We', long: 'Wednesday' },
  { short: 'Th', long: 'Thursday' },
  { short: 'Fr', long: 'Friday' },
  { short: 'Sa', long: 'Saturday' },
  { short: 'Su', long: 'Sunday' },
];

const pad = (n: number) => String(n).padStart(2, '0');
const pad4 = (n: number) => String(n).padStart(4, '0');

function utc(day: string): Date {
  const [y, m, d] = day.split('-').map(Number);
  const t = new Date(Date.UTC(2000, m - 1, d));
  t.setUTCFullYear(y);
  return t;
}
function iso(t: Date): string {
  return `${pad4(t.getUTCFullYear())}-${pad(t.getUTCMonth() + 1)}-${pad(t.getUTCDate())}`;
}

/** Whether year, month (1-12) and day make a real calendar day. */
export function realDay(y: number, m: number, d: number): boolean {
  if (!Number.isInteger(y) || !Number.isInteger(m) || !Number.isInteger(d)) return false;
  if (y < 1 || y > 9999 || m < 1 || m > 12 || d < 1) return false;
  return d <= daysIn(y, m);
}
/** Days in a month (1-12). */
export function daysIn(y: number, m: number): number {
  return [31, (y % 4 === 0 && y % 100 !== 0) || y % 400 === 0 ? 29 : 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31][m - 1];
}

/** Today (or `at`) as a local `YYYY-MM-DD`. */
export function localDay(at = new Date()): string {
  return `${pad4(at.getFullYear())}-${pad(at.getMonth() + 1)}-${pad(at.getDate())}`;
}
/** The local time of `at` as `HH:mm`. */
export function localTime(at = new Date()): string {
  return `${pad(at.getHours())}:${pad(at.getMinutes())}`;
}

/** A value split in its day and time (time is '' for a plain day), or null when it isn't one. */
export function splitValue(value: string | null | undefined): { day: string; time: string } | null {
  const m = /^(\d{4})-(\d{2})-(\d{2})(?:T(\d{2}):(\d{2})(?::\d{2}(?:\.\d+)?)?)?$/.exec(value ?? '');
  if (!m || !realDay(+m[1], +m[2], +m[3])) return null;
  if (m[4] !== undefined && (+m[4] > 23 || +m[5] > 59)) return null;
  return { day: `${m[1]}-${m[2]}-${m[3]}`, time: m[4] !== undefined ? `${m[4]}:${m[5]}` : '' };
}
/** The day part of a value, or '' when there is none. */
export function dayOf(value: string | null | undefined): string {
  return splitValue(value)?.day ?? '';
}
/** A value of the kind from a day and a time (`HH:mm`). */
export function compose(day: string, time: string, kind: DateKind): string {
  return kind === 'datetime' ? `${day}T${time || '00:00'}` : day;
}

/** A value as people read it: `2026/12/22`, `2026/12/22 14:30`; '' when there is none. */
export function formatValue(value: string | null | undefined, kind: DateKind): string {
  const v = splitValue(value);
  if (!v) return '';
  const day = v.day.replaceAll('-', '/');
  return kind === 'datetime' ? `${day} ${v.time || '00:00'}` : day;
}

/** `HH:mm` (also `H:mm`, `HHmm`) to `HH:mm`, or null. */
export function parseTime(text: string): string | null {
  const m = /^(\d{1,2})(?::|\.|h)?(\d{2})$/.exec(text.trim());
  if (!m || +m[1] > 23 || +m[2] > 59) return null;
  return `${pad(+m[1])}:${m[2]}`;
}

/**
 * What someone typed, as a value of the kind: `2026/12/22`, `2026-12-22` or `22.12.2026`, with an
 * optional time (` 14:30`, `T14:30`). '' for an empty field, null when it can't be read. A datetime
 * typed without a time keeps `keepTime`.
 */
export function parseTyped(text: string, kind: DateKind, keepTime = '00:00'): string | null {
  const s = text.trim();
  if (!s) return '';
  let y: number, mo: number, d: number, rest: string | undefined;
  const ymd = /^(\d{4})[/\-.](\d{1,2})[/\-.](\d{1,2})(?:(?:\s+|T|,\s*)(.+))?$/.exec(s);
  const dmy = /^(\d{1,2})\.(\d{1,2})\.(\d{4})(?:(?:\s+|,\s*)(.+))?$/.exec(s);
  if (ymd) [y, mo, d, rest] = [+ymd[1], +ymd[2], +ymd[3], ymd[4]];
  else if (dmy) [y, mo, d, rest] = [+dmy[3], +dmy[2], +dmy[1], dmy[4]];
  else return null;
  if (!realDay(y, mo, d)) return null;
  const day = `${pad4(y)}-${pad(mo)}-${pad(d)}`;
  let time = keepTime;
  if (rest !== undefined) {
    // Seconds (14:30:00), as an ISO value carries them, are dropped.
    const t = parseTime(rest.replace(/^(\d{1,2}:\d{2}):\d{2}(?:\.\d+)?$/, '$1'));
    if (!t) return null;
    time = t;
  }
  return compose(day, time, kind);
}

/** `day` moved by `n` days. */
export function addDays(day: string, n: number): string {
  const t = utc(day);
  t.setUTCDate(t.getUTCDate() + n);
  return iso(t);
}
/** `day` moved by `n` months, kept inside the month it lands in (Jan 31 + 1 month = Feb 28 or 29). */
export function addMonths(day: string, n: number): string {
  const [y, m, d] = day.split('-').map(Number);
  const total = y * 12 + (m - 1) + n;
  const ny = Math.floor(total / 12);
  const nm = (total % 12) + 1;
  if (ny < 1 || ny > 9999) return day;
  return `${pad4(ny)}-${pad(nm)}-${pad(Math.min(d, daysIn(ny, nm)))}`;
}
/** Monday = 0 … Sunday = 6. */
export function weekday(day: string): number {
  return (utc(day).getUTCDay() + 6) % 7;
}
export const weekStart = (day: string) => addDays(day, -weekday(day));
export const weekEnd = (day: string) => addDays(day, 6 - weekday(day));

/** The 42 days (6 weeks, Monday first) the grid shows for a month (1-12). */
export function monthGrid(year: number, month: number): string[] {
  const first = `${pad4(year)}-${pad(month)}-01`;
  const start = weekStart(first);
  return Array.from({ length: 42 }, (_, i) => addDays(start, i));
}

/** Whether a day is inside `min` and `max` (either may be a day or a datetime, or empty). */
export function dayAllowed(day: string, min?: string | null, max?: string | null): boolean {
  const lo = dayOf(min);
  const hi = dayOf(max);
  return !(lo && day < lo) && !(hi && day > hi);
}

/** Values compare as text once they have the same shape: a day becomes its first minute. */
function norm(value: string, kind: DateKind): string {
  const v = splitValue(value);
  if (!v) return '';
  return kind === 'datetime' ? `${v.day}T${v.time || '00:00'}` : v.day;
}

/** Why a value is outside `min`/`max` (in words, for the field's validity), or ''. */
export function rangeMessage(value: string, kind: DateKind, min?: string | null, max?: string | null): string {
  const v = norm(value, kind);
  if (!v) return '';
  const lo = min ? norm(min, kind) : '';
  const hi = max ? norm(max, kind) : '';
  if (lo && v < lo) return `Pick ${formatValue(lo, kind)} or later.`;
  if (hi && v > hi) return `Pick ${formatValue(hi, kind)} or earlier.`;
  return '';
}

/** A value pulled inside `min`/`max`. */
export function clampValue(value: string, kind: DateKind, min?: string | null, max?: string | null): string {
  const v = norm(value, kind);
  const lo = min ? norm(min, kind) : '';
  const hi = max ? norm(max, kind) : '';
  if (lo && v < lo) return lo;
  if (hi && v > hi) return hi;
  return value;
}

/** A day spelled out for a screen reader: `Monday 2026/12/22`. */
export function dayName(day: string): string {
  return `${WEEKDAYS[weekday(day)].long} ${day.replaceAll('-', '/')}`;
}
