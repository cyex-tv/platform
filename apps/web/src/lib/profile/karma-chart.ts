// The Upload standing tab's chart and words (ADR 0041, amendment 1): the points over time as
// steps, the 100 line, and what each change was. Pure, so it is tested.
import { count } from '$lib/format';
import type { KarmaEventKind } from '$lib/gql/graphql';
import { DEFAULT_RULES, stepFor, type StandingRules } from '$lib/standing/rules';

export type Point = { at: string; points: number };
export type Box = { width: number; height: number; left: number; right: number; top: number; bottom: number };

/** A dot: the changes `first` to `last` (indexes, oldest first), where the last of them left the points. */
export type Dot = { x: number; y: number; at: string; points: number; first: number; last: number };

/** Dots nearer than this (in px) would cover each other and the line between them. */
const APART = 12;

export type Chart = {
  /** The step line, an SVG path. */
  line: string;
  /** The area under it down to 0, an SVG path. */
  area: string;
  /** Where a value sits, top to bottom. */
  y: (points: number) => number;
  /** Where a time sits, left to right. */
  x: (ms: number) => number;
  /** The changes, oldest first. Ones too close together to tell apart share a dot, at the last of them. */
  dots: Dot[];
  /** The y labels: 0, the threshold, and the lowest and highest when far from those. */
  ticks: number[];
  /** The first and last time. */
  from: number;
  to: number;
};

const round = (n: number) => Math.round(n * 10) / 10;

/** The chart of `series` (oldest first) in `box`, with the `threshold` line always in range. */
export function stepChart(series: readonly Point[], threshold: number, box: Box): Chart {
  const times = series.map((p) => Date.parse(p.at));
  const values = series.map((p) => p.points);
  const to = times.length ? Math.max(...times) : Date.now();
  let from = times.length ? Math.min(...times) : to;
  // One moment only (nothing has happened yet): show the last 30 days so the line has length.
  if (to - from < 86_400_000) from = to - 30 * 86_400_000;
  const top = Math.max(threshold, ...values, 0);
  const bottom = Math.min(0, ...values);
  const span = top - bottom || 1;
  const hi = top + span * 0.08;
  const lo = bottom - (bottom < 0 ? span * 0.08 : 0);
  const inner = { w: Math.max(1, box.width - box.left - box.right), h: Math.max(1, box.height - box.top - box.bottom) };
  const x = (ms: number) => round(box.left + ((ms - from) / (to - from)) * inner.w);
  const y = (v: number) => round(box.top + ((hi - v) / (hi - lo)) * inner.h);
  const pts = series.map((p, i) => ({ x: x(times[i]), y: y(p.points), at: p.at, points: p.points }));
  let line = '';
  if (pts.length) {
    const first = pts[0];
    line = `M${x(from)},${first.y}`;
    if (first.x > x(from)) line += `H${first.x}`;
    for (let i = 1; i < pts.length; i++) line += `H${pts[i].x}V${pts[i].y}`;
    const last = pts[pts.length - 1];
    if (last.x < x(to)) line += `H${x(to)}`;
  }
  const zero = y(0);
  const area = line ? `${line}V${zero}H${x(from)}Z` : '';
  const ticks = [0, threshold];
  for (const v of [Math.min(...values, 0), Math.max(...values, 0)]) {
    if (!ticks.some((t) => Math.abs(t - v) < span * 0.12)) ticks.push(v);
  }
  // The dots: each change, without the first point (the value before) and the last ("now"). From
  // the newest back, a change too close to the dot after it joins that one.
  const dots: Dot[] = [];
  for (let i = pts.length - 2; i >= 1; i--) {
    const next = dots.at(-1);
    if (next && next.x - pts[i].x < APART) next.first = i - 1;
    else dots.push({ ...pts[i], first: i - 1, last: i - 1 });
  }
  dots.reverse();
  return { line, area, y, x, dots, ticks: ticks.sort((a, b) => a - b), from, to };
}

/** What a change was, in a short, plain phrase: the tab is public (amendment 2), so nothing names staff. */
export const KIND_LABEL: Record<KarmaEventKind, string> = {
  APPROVED: 'Emote approved',
  DENIED: 'Unlisted',
  REMOVED: 'Removed',
  RESET: 'Reset',
  DECAY: 'No uploads for 30 days',
  IMPORTED: 'Imported',
};

/** What an approval adds when it makes the streak `streak` (ADR 0041; ADR 0070: by default +1 to the 10th, +2 to the 20th, +3 after). */
export const step = (streak: number, rules: StandingRules = DEFAULT_RULES) => stepFor(rules, streak);

/**
 * How many approvals in a row, from `streak`, earn `toGo` points (0 when nothing is left to
 * earn); null when approvals can't get there (rules where they add nothing).
 */
export function approvalsTo(toGo: number, streak: number, rules: StandingRules = DEFAULT_RULES): number | null {
  let n = 0;
  for (let sum = 0, s = streak; sum < toGo; n++) {
    if (n >= 100_000) return null;
    sum += step(++s, rules);
  }
  return n;
}

/** A change's kind as words; the decay names the live number of days. */
export function kindLabel(kind: KarmaEventKind, rules: StandingRules = DEFAULT_RULES): string {
  return kind === 'DECAY' ? `No uploads for ${count(rules.decayDays)} ${rules.decayDays === 1 ? 'day' : 'days'}` : KIND_LABEL[kind];
}

/** A change as text: +3, -10, 0. */
export const signed = (n: number) => (n > 0 ? `+${count(n)}` : count(n));

/** "1 point", "4 points". */
export const points = (n: number) => `${count(n)} ${Math.abs(n) === 1 ? 'point' : 'points'}`;
