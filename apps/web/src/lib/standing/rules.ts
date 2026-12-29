// Upload standing rules (ADR 0070): the numbers everyone is held to, their defaults, their
// ranges (the same as the API's, so the admin form says what the API would) and the words the
// profile, the guidelines and the admin page use for them.
import { count } from '$lib/format';

export type StandingRules = {
  threshold: number;
  floor: number;
  decayFloor: number;
  deniedPenalty: number;
  removedPenalty: number;
  decayPoints: number;
  decayDays: number;
  importedPoints: number;
  step1Points: number;
  step1UpTo: number;
  step2Points: number;
  step2UpTo: number;
  step3Points: number;
  seasonalMinPoints: number;
};

export type RuleKey = keyof StandingRules;

/** The numbers before they could be tuned, and the API's defaults. Shown until the live ones load. */
export const DEFAULT_RULES: StandingRules = {
  threshold: 100,
  floor: -50,
  decayFloor: 0,
  deniedPenalty: 3,
  removedPenalty: 10,
  decayPoints: 10,
  decayDays: 30,
  importedPoints: 1,
  step1Points: 1,
  step1UpTo: 10,
  step2Points: 2,
  step2UpTo: 20,
  step3Points: 3,
  seasonalMinPoints: 0,
};

export const RULE_KEYS = Object.keys(DEFAULT_RULES) as RuleKey[];

/** Just the numbers of an answer that carries more (`updatedAt`, `__typename`). */
export function rulesOf(r: StandingRules): StandingRules {
  return Object.fromEntries(RULE_KEYS.map((k) => [k, r[k]])) as StandingRules;
}

/** Each field's label and range; a range may hang on other fields. */
export const RANGES: Record<RuleKey, { label: string; range: (r: StandingRules) => [number, number] }> = {
  threshold: { label: 'Instant approval', range: () => [1, 10_000] },
  floor: { label: 'Floor', range: () => [-1000, 0] },
  decayFloor: { label: 'Decay floor', range: (r) => [r.floor, r.threshold - 1] },
  seasonalMinPoints: { label: 'Seasonal minimum', range: (r) => [r.floor, r.threshold] },
  step1Points: { label: 'Step 1 points', range: () => [0, 100] },
  step1UpTo: { label: 'Step 1 streak', range: () => [1, 9_999] },
  step2Points: { label: 'Step 2 points', range: () => [0, 100] },
  step2UpTo: { label: 'Step 2 streak', range: (r) => [r.step1UpTo + 1, 10_000] },
  step3Points: { label: 'Step 3 points', range: () => [0, 100] },
  importedPoints: { label: 'Imported points', range: () => [0, 100] },
  deniedPenalty: { label: 'Denied penalty', range: () => [0, 1000] },
  removedPenalty: { label: 'Removed penalty', range: (r) => [r.deniedPenalty, 1000] },
  decayPoints: { label: 'Decay points', range: () => [0, 1000] },
  decayDays: { label: 'Decay days', range: () => [1, 365] },
};

/** A box's text as a whole number, or null when it isn't one. */
export function parseRule(text: string): number | null {
  const t = text.trim().replace(/\./g, '');
  return /^-?\d{1,6}$/.test(t) ? Number(t) : null;
}

/** What is wrong with one field, in the API's words, or null. `values` are the boxes' numbers. */
export function ruleProblem(key: RuleKey, values: Partial<Record<RuleKey, number | null>>): string | null {
  const v = values[key];
  if (v === null || v === undefined) return 'Enter a whole number.';
  const known = { ...DEFAULT_RULES, ...Object.fromEntries(Object.entries(values).filter(([, x]) => x !== null && x !== undefined)) } as StandingRules;
  const [min, max] = RANGES[key].range(known);
  return v >= min && v <= max ? null : `${RANGES[key].label} must be between ${count(min)} and ${count(max)}.`;
}

/** Every problem, by field. */
export function ruleProblems(values: Partial<Record<RuleKey, number | null>>): Partial<Record<RuleKey, string>> {
  const out: Partial<Record<RuleKey, string>> = {};
  for (const k of RULE_KEYS) {
    const p = ruleProblem(k, values);
    if (p) out[k] = p;
  }
  return out;
}

/** What an approval adds when it makes the streak `streak`. */
export function stepFor(r: StandingRules, streak: number): number {
  return streak <= r.step1UpTo ? r.step1Points : streak <= r.step2UpTo ? r.step2Points : r.step3Points;
}

const ord = (n: number) => {
  const t = n % 100;
  const s = t >= 11 && t <= 13 ? 'th' : n % 10 === 1 ? 'st' : n % 10 === 2 ? 'nd' : n % 10 === 3 ? 'rd' : 'th';
  return `${count(n)}${s}`;
};
const pts = (n: number) => `${count(n)} ${Math.abs(n) === 1 ? 'point' : 'points'}`;
const days = (n: number) => `${count(n)} ${n === 1 ? 'day' : 'days'}`;

/** The three bands of the streak, as the rules list shows them: "1st to 10th in a row". */
export function stepBands(r: StandingRules): { label: string; points: number }[] {
  return [
    { label: r.step1UpTo === 1 ? '1st in a row' : `1st to ${ord(r.step1UpTo)} in a row`, points: r.step1Points },
    { label: r.step2UpTo === r.step1UpTo + 1 ? `${ord(r.step2UpTo)} in a row` : `${ord(r.step1UpTo + 1)} to ${ord(r.step2UpTo)} in a row`, points: r.step2Points },
    { label: `${ord(r.step2UpTo + 1)} in a row and on`, points: r.step3Points },
  ];
}

/** "unlisted -3, removed -10, and -10 for every 30 days without an upload, down to 0". */
export function lowers(r: StandingRules): string {
  const decay = r.decayPoints > 0 ? `, and -${count(r.decayPoints)} for every ${days(r.decayDays)} without an upload, down to ${count(r.decayFloor)}` : '';
  return `unlisted -${count(r.deniedPenalty)}, removed -${count(r.removedPenalty)}${decay}`;
}

/** The rules in plain words, for the admin page's summary. */
export function summary(r: StandingRules): string {
  const s1 = r.step1UpTo === 1 ? 'the first' : `the first ${count(r.step1UpTo)}`;
  const s2 = r.step2UpTo - r.step1UpTo === 1 ? 'the next one' : `the next ${count(r.step2UpTo - r.step1UpTo)}`;
  const decay =
    r.decayPoints > 0
      ? ` Every ${days(r.decayDays)} without an upload or import takes ${pts(r.decayPoints)}, but time alone never goes below ${count(r.decayFloor)}.`
      : ' Time takes nothing.';
  return (
    `Uploads are approved at once from ${pts(r.threshold)}. ` +
    `Each approval adds ${pts(r.step1Points)} for ${s1} in a row, ${pts(r.step2Points)} for ${s2}, then ${pts(r.step3Points)}. ` +
    `An import adds ${pts(r.importedPoints)}, which doesn’t count towards that. ` +
    `A denial or unlisting takes ${pts(r.deniedPenalty)}, a removal ${pts(r.removedPenalty)}, never below ${count(r.floor)}.` +
    decay +
    ` Seasonal links need at least ${pts(r.seasonalMinPoints)}.`
  );
}
