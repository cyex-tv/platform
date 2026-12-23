// Small pure parts of the public set page (/sets/<id>): the in-set search, the capacity line,
// and the words for what cloning did or why it didn't.
import { count } from '$lib/format';

type Named = { name: string; emote: { name: string } };

/** The members whose name in the set, or the emote's own name, contains `needle` (any case). */
export function filterMembers<T extends Named>(items: readonly T[], needle: string): T[] {
  const n = needle.trim().toLowerCase();
  if (!n) return [...items];
  return items.filter((m) => m.name.toLowerCase().includes(n) || m.emote.name.toLowerCase().includes(n));
}

/** `12 / 1.000`. */
export function capacityText(used: number, capacity: number): string {
  return `${count(used)} / ${count(capacity)}`;
}

/** `12 of 1.000 emotes used`: the same figure for a screen reader. */
export function capacityLabel(used: number, capacity: number): string {
  return `${count(used)} of ${count(capacity)} emotes used`;
}

/** How full, 0 to 100 (whole numbers; 0 when there is no capacity). */
export function fillPercent(used: number, capacity: number): number {
  if (!(capacity > 0) || !(used > 0)) return 0;
  return Math.min(100, Math.round((used / capacity) * 100));
}

/** What a finished clone says: how many came along and why the rest didn't. */
export function cloneOutcome(copied: number, skipped: number): string {
  const c = `${count(copied)} ${copied === 1 ? 'emote' : 'emotes'} copied.`;
  if (skipped <= 0) return c;
  // A full set (1000) is the one reason that shows in the numbers; otherwise it was privacy or a removed emote.
  return `${c} ${count(skipped)} left out: ${copied >= 1000 ? 'the set is full.' : 'private or no longer available.'}`;
}

/** The sentence for a failed clone, from the API's error code. */
export function cloneError(code: string | undefined, fallback: string): string {
  switch (code) {
    case 'signed_out':
      return 'Sign in to clone this set.';
    case 'not_found':
      return 'This set has been deleted or made private.';
    case 'rate_limited':
      return 'You’ve cloned too many sets recently. Try again later.';
    case 'bad_name':
      return 'Set names must be 1 to 100 characters.';
    case 'forbidden':
      return 'This account can’t create sets.';
    case 'offline':
      return fallback;
    default:
      return fallback || 'Couldn’t clone the set. Try again.';
  }
}
