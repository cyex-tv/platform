// Emote slot settings (ADR 0103): how many emotes channel sets hold, and what subscribed months add.
// Staff change them on /admin/slots, so nothing on the site may quote them as fixed numbers: copy
// takes them from `slotRules()` (./slots-live.svelte), help articles through `fillSlots`.
import { count } from '$lib/format';

export type SlotRules = { /** Slots everyone has. */ base: number; /** What subscribing and each subscribed month add. */ step: number; /** The most subscribed time unlocks. */ max: number };
export type SlotKey = keyof SlotRules;

/** The API's defaults, shown until the live numbers load. */
export const DEFAULT_SLOTS: SlotRules = { base: 1000, step: 50, max: 2500 };
export const SLOT_KEYS: SlotKey[] = ['base', 'step', 'max'];

/** Just the numbers of an answer that carries more. */
export const slotsOf = (r: SlotRules): SlotRules => ({ base: r.base, step: r.step, max: r.max });

/** Each number's label and range, the same as the API's. */
export const SLOT_RANGES: Record<SlotKey, { label: string; range: (r: SlotRules) => [number, number] }> = {
  base: { label: 'Starting slots', range: () => [100, 10_000] },
  step: { label: 'Slots per month', range: () => [1, 1000] },
  max: { label: 'The most', range: (r) => [Math.min(Math.max(r.base, 100), 10_000), 10_000] },
};

/** What is wrong with one number, in the API's words, or null. */
export function slotProblem(key: SlotKey, values: Record<SlotKey, number | null>): string | null {
  const v = values[key];
  if (v === null) return 'Enter a whole number.';
  const [min, max] = SLOT_RANGES[key].range({ base: values.base ?? DEFAULT_SLOTS.base, step: values.step ?? 1, max: values.max ?? 0 });
  return v >= min && v <= max ? null : `${SLOT_RANGES[key].label} must be between ${count(min)} and ${count(max)}.`;
}

/** Slots after `months` whole subscribed months (0: the moment you subscribe). */
export const slotsAfter = (r: SlotRules, months: number): number => Math.min(r.max, r.base + r.step * (months + 1));

/** Subscribed months until the most is reached (0: on subscribing). */
export const monthsToMax = (r: SlotRules): number => Math.max(0, Math.ceil((r.max - r.base) / r.step) - 1);

/** Puts the numbers into copy written with `{slots.base}`, `{slots.step}` and `{slots.max}`. */
export const fillSlots = (text: string, r: SlotRules): string => text.replace(/\{slots\.(base|step|max)\}/g, (_, k: SlotKey) => count(r[k]));
