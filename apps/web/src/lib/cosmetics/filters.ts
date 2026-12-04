// The filters of the cosmetics picker: what each badge or paint is (its colours, how it is drawn,
// whether it moves, how the account got it), and which of those the picker offers for a list.
// Options in one group widen the result (red or blue); groups narrow each other (blue and animated).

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
  shadows: readonly unknown[];
  image?: { animated?: boolean | null } | null;
  requiresSubscription?: boolean | null;
};
type BadgeLike = { image?: { animated?: boolean | null } | null; requiresSubscription?: boolean | null };

/** A paint's colour families: its gradient's stops, or the one colour of a plain or image paint. */
export function paintHues(p: PaintLike): Hue[] {
  const raw = p.kind !== 'IMAGE' && p.stops.length ? p.stops.map((s) => s.color) : [p.color];
  const have = new Set(raw.map(hueOf).filter((h): h is Hue => h !== null));
  return HUES.map((h) => h.id).filter((id) => have.has(id));
}

export type Group = 'color' | 'style' | 'effect' | 'access';
export type Option = { group: Group; id: string; label: string; swatch?: string };
/** What one badge or paint is: the ids of the options it matches. */
export type Facts = ReadonlySet<string>;
/** How the account holds it. */
export type Held = { locked: boolean; reward: boolean };

const STYLE: Option[] = [
  { group: 'style', id: 'solid', label: 'Solid' },
  { group: 'style', id: 'gradient', label: 'Gradient' },
  { group: 'style', id: 'image', label: 'Image' },
];
const SHADOW: Option = { group: 'effect', id: 'shadow', label: 'Shadow' };
const ANIMATED: Option = { group: 'effect', id: 'animated', label: 'Animated' };
const STILL: Option = { group: 'effect', id: 'still', label: 'Still' };
const ACCESS: Option[] = [
  { group: 'access', id: 'usable', label: 'Can wear' },
  { group: 'access', id: 'locked', label: 'Locked' },
  { group: 'access', id: 'subscriber', label: 'Subscriber' },
  { group: 'access', id: 'reward', label: 'Reward' },
];

/** Every option a paint list can offer, in order. */
export const PAINT_OPTIONS: Option[] = [
  ...HUES.map((h): Option => ({ group: 'color', id: h.id, label: h.label, swatch: h.swatch })),
  ...STYLE,
  ANIMATED,
  SHADOW,
  ...ACCESS,
];
/** Every option a badge list can offer: a badge is a picture, so it has no colours or style. */
export const BADGE_OPTIONS: Option[] = [ANIMATED, STILL, ...ACCESS];

const access = (c: { requiresSubscription?: boolean | null }, held: Held) => [
  held.locked ? 'locked' : 'usable',
  ...(c.requiresSubscription ? ['subscriber'] : []),
  ...(held.reward ? ['reward'] : []),
];

export function paintFacts(p: PaintLike, held: Held): Facts {
  const colours = new Set(p.stops.map((s) => s.color.toLowerCase()));
  const style = p.kind === 'IMAGE' ? 'image' : colours.size > 1 ? 'gradient' : 'solid';
  return new Set([...paintHues(p), style, ...(p.image?.animated && p.kind === 'IMAGE' ? ['animated'] : []), ...(p.shadows.length ? ['shadow'] : []), ...access(p, held)]);
}

export function badgeFacts(b: BadgeLike, held: Held): Facts {
  return new Set([b.image?.animated ? 'animated' : 'still', ...access(b, held)]);
}

/**
 * The options worth offering for a list: those that some of it matches and some of it doesn't
 * (one that every item matches, or none, would change nothing), plus whatever is picked already.
 */
export function offered(options: Option[], facts: readonly Facts[], picked: ReadonlySet<string>): Option[] {
  return options.filter((o) => {
    if (picked.has(o.id)) return true;
    const n = facts.filter((f) => f.has(o.id)).length;
    return n > 0 && n < facts.length;
  });
}

/** Whether an item passes: in every group with a pick, it matches at least one of the picks. */
export function passes(options: Option[], facts: Facts, picked: ReadonlySet<string>): boolean {
  if (!picked.size) return true;
  const groups = new Map<Group, boolean>();
  for (const o of options) {
    if (!picked.has(o.id)) continue;
    groups.set(o.group, (groups.get(o.group) ?? false) || facts.has(o.id));
  }
  return [...groups.values()].every(Boolean);
}

/** Clicking an option: on if it was off, off if it was on. */
export function toggled(picked: ReadonlySet<string>, id: string): Set<string> {
  const next = new Set(picked);
  if (!next.delete(id)) next.add(id);
  return next;
}
