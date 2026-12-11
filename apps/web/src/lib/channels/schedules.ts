// Channel set schedules (ADR 0065): the sentences the Schedule block shows. Times of a schedule
// are shown in its own time zone (normally the owner's), the "Now" line in the viewer's.
import { clean } from '$lib/format';
import type { SetSchedulesFieldsFragment } from '$lib/gql/graphql';

export type Schedules = SetSchedulesFieldsFragment;
export type Schedule = Schedules['schedules'][number];

export const DAY_NAMES = ['Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat', 'Sun'] as const;
export const MAX_SCHEDULES = 10;

/** The viewer's IANA time zone ("Europe/Berlin"). */
export function browserZone(): string {
  try {
    return Intl.DateTimeFormat().resolvedOptions().timeZone || 'UTC';
  } catch {
    return 'UTC';
  }
}

/** Days 1 (Monday) to 7 (Sunday) as a phrase: "every day", "on weekdays", "on Mon, Wed, Fri". */
export function daysText(days: readonly number[]): string {
  const set = [...new Set(days)].filter((d) => d >= 1 && d <= 7).sort();
  const key = set.join('');
  if (key === '1234567') return 'every day';
  if (key === '12345') return 'on weekdays';
  if (key === '67') return 'on weekends';
  return `on ${set.map((d) => DAY_NAMES[d - 1]).join(', ')}`;
}

type Parts = { y: number; m: number; d: number; time: string; weekday: number };

const formats = new Map<string, Intl.DateTimeFormat>();
function partsIn(at: Date, zone: string): Parts {
  let f = formats.get(zone);
  if (!f) {
    f = new Intl.DateTimeFormat('en-GB', { timeZone: zone, year: 'numeric', month: '2-digit', day: '2-digit', hour: '2-digit', minute: '2-digit', weekday: 'short', hourCycle: 'h23' });
    formats.set(zone, f);
  }
  const p = Object.fromEntries(f.formatToParts(at).map((x) => [x.type, x.value]));
  return { y: +p.year, m: +p.month, d: +p.day, time: `${p.hour}:${p.minute}`, weekday: DAY_NAMES.indexOf(p.weekday as (typeof DAY_NAMES)[number]) + 1 };
}

const dayNumber = (p: Parts) => Date.UTC(p.y, p.m - 1, p.d) / 86_400_000;
const pad = (n: number) => String(n).padStart(2, '0');

/**
 * When, close to `now`: "today 18:00", "tomorrow 07:00", "Fri 18:00" within the week ahead,
 * else "2026/12/18 18:00". `at` puts the word "at" before the time and "on" before a day.
 */
export function whenText(iso: string, zone: string, now: Date, at = false): string {
  const p = partsIn(new Date(iso), zone);
  const days = dayNumber(p) - dayNumber(partsIn(now, zone));
  const time = at ? `at ${p.time}` : p.time;
  if (days === 0) return `today ${time}`;
  if (days === 1) return `tomorrow ${time}`;
  const day = days > 1 && days < 7 ? DAY_NAMES[p.weekday - 1] : `${p.y}/${pad(p.m)}/${pad(p.d)}`;
  return at ? `on ${day} ${time}` : `${day} ${time}`;
}

/** A schedule as one sentence: "Night, every day 23:00–07:00", "Subathon, Fri 18:00 until Mon 08:00". */
export function scheduleSentence(s: Schedule, now: Date, zone = browserZone()): string {
  const name = clean(s.setName);
  const other = s.timeZone !== zone ? ` (${s.timeZone.replace(/_/g, ' ')} time)` : '';
  if (s.kind === 'WEEKLY') return `${name}, ${daysText(s.days)} ${s.startTime}–${s.endTime}${other}`;
  if (!s.startsAt || !s.endsAt) return name;
  return `${name}, ${whenText(s.startsAt, s.timeZone, now)} until ${whenText(s.endsAt, s.timeZone, now)}${other}`;
}

/** What is active now and what happens next: "Now: Main. Night starts today at 23:00." */
export function statusLine(d: Schedules, now: Date, zone = browserZone()): string {
  const active = d.activeSetName ? clean(d.activeSetName) : 'no set';
  let line = `Now: ${active}.`;
  if (d.next) {
    const when = whenText(d.next.at, zone, now, true);
    const set = d.next.setName ? clean(d.next.setName) : 'no set';
    line += d.next.starts ? ` ${set} starts ${when}.` : ` Back to ${set} ${when}.`;
  }
  return line;
}

/** The next full hour, as a date and time field's value in the viewer's zone ("2026-12-11T19:00"). */
export function nextHourLocal(now: Date, plusHours = 1): string {
  const d = new Date(now.getTime() + plusHours * 3_600_000);
  return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}T${pad(d.getHours())}:00`;
}
