// A set's capacity (ADR 0017, amendment 2026/11/22): what the capacity field takes and says. The
// API's setCapacityRange tells the range: from the emotes the set holds (at least 1) to the owner's
// role limit (1.000 unless a role raises it) or the slots their subscribed time unlocked (ADR 0057),
// or 1.000.000 for staff.
import { count } from '$lib/format';

export type CapacityRange = { min: number; max: number; ownerMax: number; used: number; staff: boolean; unlocked?: number | null };

/** What every account starts with, the most subscribed time unlocks, and what each step adds (ADR 0057). */
export const SLOTS_BASE = 1000;
export const SLOTS_MAX = 2500;
export const SLOTS_STEP = 50;

/** The line about slots unlocked by subscribed time, on your own channel set (null: not yours). */
export function unlockedHint(unlocked: number | null | undefined): string | null {
  if (unlocked == null) return null;
  if (unlocked >= SLOTS_MAX) return `You’ve unlocked ${count(SLOTS_MAX)} slots, the most.`;
  if (unlocked <= SLOTS_BASE) return `Subscribing adds ${count(SLOTS_STEP)} slots, and each subscribed month ${count(SLOTS_STEP)} more, up to ${count(SLOTS_MAX)}.`;
  return `You’ve unlocked ${count(unlocked)} slots. Each subscribed month adds ${count(SLOTS_STEP)}, up to ${count(SLOTS_MAX)}.`;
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
export function rangeHint(range: CapacityRange): string {
  const span = `${count(Math.max(1, range.min))} to ${count(range.max)} slots`;
  const held = range.used ? `: it holds ${count(range.used)}` : '';
  const staff = range.staff && range.max > range.ownerMax ? ` Staff override: above the owner limit of ${count(range.ownerMax)}.` : '';
  // `unlocked` comes only for your own channel set, so it shows for staff owners too.
  const unlocked = unlockedHint(range.unlocked);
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
