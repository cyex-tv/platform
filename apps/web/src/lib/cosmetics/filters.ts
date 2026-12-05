// The filters of the cosmetics picker's menu (owner rule, 2026/12/05): a paint's colours, when a
// badge or paint was released (one month, or a timeframe when that is switched on) and whether it
// moves. Colours widen the result (red or blue); the three kinds narrow each other.
import { dayOf, type DayRange } from '$lib/profile/range';

export type Hue = 'red' | 'orange' | 'yellow' | 'green' | 'teal' | 'blue' | 'purple' | 'pink' | 'white' | 'grey' | 'black';

/** The colour families, in the order they are offered, each with the swatch that stands for it. */
export const HUES: { id: Hue; label: string; swatch: string }[] = [
  { id: 'red', label: 'Red', swatch: '#e5484d' },
  { id: 'orange', label: 'Orange', swatch: '#f76b15' },
  { id: 'yellow', label: 'Yellow', swatch: '#f5d90a' },
  { id: 'green', label: 'Green', swatch: '#30a46c' },
  { id: 'teal', label: 'Teal', swatch: '#12a594' },
  { id: 'blue', label: 'Blue', swatch: '#3e82f7' },
  { id: 'purple', label: 'Purple', swatch: '#8e4ec6' },
  { id: 'pink', label: 'Pink', swatch: '#e93d9e' },
  { id: 'white', label: 'White', swatch: '#f4f4f2' },
  { id: 'grey', label: 'Grey', swatch: '#8b8d98' },
  { id: 'black', label: 'Black', swatch: '#18181b' },
];

/** The family of `#RGB`, `#RRGGBB` or `#RRGGBBAA`; null for anything else, and for a clear colour. */
export function hueOf(hex: string | null | undefined): Hue | null {
  const m = /^#([0-9a-f]{3}|[0-9a-f]{6}|[0-9a-f]{8})$/i.exec(hex?.trim() ?? '');
  if (!m) return null;
  let h = m[1];
  if (h.length === 3) h = [...h].map((c) => c + c).join('');
  if (h.length === 8 && parseInt(h.slice(6), 16) < 26) return null; // under 10% opacity: not a colour you see
  const [r, g, b] = [0, 2, 4].map((i) => parseInt(h.slice(i, i + 2), 16) / 255);
  const max = Math.max(r, g, b);
  const min = Math.min(r, g, b);
  const l = (max + min) / 2;
  const d = max - min;
  const s = d === 0 ? 0 : d / (1 - Math.abs(2 * l - 1));
  if (l <= 0.1) return 'black';
  if (l >= 0.93) return 'white';
  if (s < 0.14) return l < 0.22 ? 'black' : l > 0.8 ? 'white' : 'grey';
  let deg = max === r ? ((g - b) / d) % 6 : max === g ? (b - r) / d + 2 : (r - g) / d + 4;
  deg = (deg * 60 + 360) % 360;
  if (deg < 14 || deg >= 345) return 'red';
  if (deg < 44) return 'orange';
  if (deg < 70) return 'yellow';
  if (deg < 160) return 'green';
  if (deg < 195) return 'teal';
  if (deg < 255) return 'blue';
  if (deg < 290) return 'purple';
  return 'pink';
}

type PaintLike = {
  kind: string;
  color?: string | null;
  stops: readonly { color: string }[];
  image?: { animated?: boolean | null } | null;
  createdAt: string;
};
type BadgeLike = { image?: { animated?: boolean | null } | null; createdAt: string };

/** A paint's colour families: its gradient's stops, or the one colour of a plain or image paint. */
export function paintHues(p: Pick<PaintLike, 'kind' | 'color' | 'stops'>): Hue[] {
  const raw = p.kind !== 'IMAGE' && p.stops.length ? p.stops.map((s) => s.color) : [p.color];
  const have = new Set(raw.map(hueOf).filter((h): h is Hue => h !== null));
  return HUES.map((h) => h.id).filter((id) => have.has(id));
}

/** What the menu is set to. `month` is `YYYY-MM` or empty; it rests while `timeframe` is on. */
export type Filter = { hues: ReadonlySet<Hue>; month: string; timeframe: boolean; range: DayRange; animated: boolean };

export const NO_FILTER: Filter = { hues: new Set(), month: '', timeframe: false, range: { from: null, to: null }, animated: false };

/** What one badge or paint is, as far as the filters go. `day` is its release day in the reader's calendar. */
export type Facts = { hues: readonly Hue[]; day: string; animated: boolean };

const dayOfIso = (iso: string) => {
  const d = new Date(iso);
  return Number.isNaN(d.getTime()) ? '' : dayOf(d);
};

export function paintFacts(p: PaintLike): Facts {
  return { hues: paintHues(p), day: dayOfIso(p.createdAt), animated: p.kind === 'IMAGE' && Boolean(p.image?.animated) };
}

export function badgeFacts(b: BadgeLike): Facts {
  return { hues: [], day: dayOfIso(b.createdAt), animated: Boolean(b.image?.animated) };
}

/** The colour families a list has, in the order they are offered. */
export function huesOf(facts: readonly Facts[]): Hue[] {
  const have = new Set(facts.flatMap((f) => f.hues));
  return HUES.map((h) => h.id).filter((id) => have.has(id));
}

/** The months (`YYYY-MM`) a list was released in, newest first. */
export function monthsOf(facts: readonly Facts[]): string[] {
  return [...new Set(facts.map((f) => f.day.slice(0, 7)).filter(Boolean))].sort().reverse();
}

/** `2026/11` from `2026-11`. */
export const monthLabel = (month: string) => month.replace('-', '/');

/** Whether the release filter narrows anything: a month, or a timeframe with at least one end. */
const dated = (f: Filter) => (f.timeframe ? Boolean(f.range.from || f.range.to) : Boolean(f.month));

/** How many of the three filters are set (colour, release, animated), for the button's count. */
export function countOf(f: Filter): number {
  return Number(f.hues.size > 0) + Number(dated(f)) + Number(f.animated);
}

/** Whether an item passes: one of the picked colours, released in the month or timeframe, and moving if asked. */
export function passes(facts: Facts, f: Filter): boolean {
  if (f.hues.size && !facts.hues.some((h) => f.hues.has(h))) return false;
  if (f.animated && !facts.animated) return false;
  if (!dated(f)) return true;
  if (!facts.day) return false;
  if (!f.timeframe) return facts.day.startsWith(f.month);
  return (!f.range.from || facts.day >= f.range.from) && (!f.range.to || facts.day <= f.range.to);
}

/** Clicking a colour: on if it was off, off if it was on. */
export function toggled(picked: ReadonlySet<Hue>, id: Hue): Set<Hue> {
  const next = new Set(picked);
  if (!next.delete(id)) next.add(id);
  return next;
}
