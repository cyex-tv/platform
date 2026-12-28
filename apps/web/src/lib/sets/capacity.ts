// A set's capacity (ADR 0017, amendment 2026/11/22): what the capacity field takes and says. The
// API's setCapacityRange tells the range: from the emotes the set holds (at least 1) to the owner's
// role limit or the slots they have (what everyone starts with, plus subscribed time: ADR 0057),
// or 1.000.000 for staff.
import { count } from '$lib/format';
import { DEFAULT_SLOTS, type SlotRules } from './slots';

export type CapacityRange = { min: number; max: number; ownerMax: number; used: number; staff: boolean; unlocked?: number | null };

/** The line about slots unlocked by subscribed time, on your own channel set (null: not yours). */
export function unlockedHint(unlocked: number | null | undefined, r: SlotRules = DEFAULT_SLOTS): string | null {
  if (unlocked == null) return null;
  if (unlocked >= r.max) return `You’ve unlocked ${count(unlocked)} slots, the most.`;
  if (unlocked <= r.base) return `Subscribing adds ${count(r.step)} slots, and each subscribed month ${count(r.step)} more, up to ${count(r.max)}.`;
  return `You’ve unlocked ${count(unlocked)} slots. Each subscribed month adds ${count(r.step)}, up to ${count(r.max)}.`;
}

/** The most any set can have (the API's STAFF_CAPACITY_MAX). */
export const CAPACITY_MAX = 1_000_000;

/** What is wrong with the typed capacity, or null. */
export function capacityProblem(raw: string, range: CapacityRange): string | null {
  const t = raw.trim().replaceAll('.', '');
  if (!t) return 'Enter a number of slots.';
  if (!/^\d+$/.test(t)) return 'Enter a whole number.';
  const n = Number(t);
  if (n < range.min) return range.used > 0 && range.min === range.used ? `This set has ${count(range.used)} emotes. Remove some first, or enter ${count(range.used)} or more.` : `Must be at least ${count(range.min)}.`;
  if (n > range.max) return `Must be ${count(range.max)} or fewer.`;
  return null;
}

/** The typed capacity as a number (dots allowed as thousands marks), or null. */
export function capacityValue(raw: string): number | null {
  const t = raw.trim().replaceAll('.', '');
  return /^\d+$/.test(t) ? Number(t) : null;
}

/** The line under the field: "24 to 1.000 slots: it holds 24." */
export function rangeHint(range: CapacityRange, rules: SlotRules = DEFAULT_SLOTS): string {
  const span = `${count(Math.max(1, range.min))} to ${count(range.max)} slots`;
  const held = range.used ? `: it holds ${count(range.used)}` : '';
  const staff = range.staff && range.max > range.ownerMax ? ` Staff override: above the owner limit of ${count(range.ownerMax)}.` : '';
  // `unlocked` comes only for your own channel set, so it shows for staff owners too.
  const unlocked = unlockedHint(range.unlocked, rules);
  return `${span}${held}.${staff}${unlocked ? ` ${unlocked}` : ''}`;
}

// A personal set's slots (ADR 0038): 3, or 10 with a subscriber role, or what staff set by hand.

/** Slots of a personal set without a subscriber role, and with one. */
export const PERSONAL_SLOTS = 3;
export const SUBSCRIBER_SLOTS = 10;

/**
 * Whether cyex.tv sells a subscription that gives the subscriber slots. It does not yet (the shop
 * sells badges and paints only), so the upsell line stays hidden until it does.
 */
export const SUBSCRIPTION_OFFERED = false;

/** "2 of 3 slots", or "10 of 3 slots" when the set holds more than it may now. */
export function slotsLine(used: number, capacity: number): string {
  return `${count(used)} of ${count(capacity)} slots`;
}

/** The sentence under it: staff override, over the limit, or the subscriber upsell; null when there is nothing to add. */
export function slotsNote(p: { used: number; capacity: number; override: number | null; offered?: boolean }): string | null {
  if (p.used > p.capacity) return `This set has ${count(p.used)} emotes, which is over its current limit. Existing emotes stay, but you’ll need to remove some before adding new ones.`;
  if (p.override != null) return 'Custom limit set by staff.';
  if ((p.offered ?? SUBSCRIPTION_OFFERED) && p.capacity < SUBSCRIBER_SLOTS) return `Subscribers get ${count(SUBSCRIBER_SLOTS)} slots.`;
  return null;
}
