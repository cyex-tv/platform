// Event gift goals (ADR 0053), the plain parts: how a goal reads, the counting window staff start
// from, and the words for the API's error codes. A "gift" is a month of a gifted subscription;
// a 1-year gift counts as 12.
import { ApiError } from '$lib/api';
import { count, date } from '$lib/format';

export const NEEDED_MAX = 1000;
export const NOTE_MAX = 200;
export const DEFAULT_DAYS = 30;

/** `1` → `1 gift`, `10` → `10 gifts`. */
export function goalLabel(needed: number): string {
  return needed === 1 ? '1 gift' : `${count(needed)} gifts`;
}

/** The goal inside a sentence: "the 10 gifts goal". */
export const goalPhrase = (needed: number): string => `the ${goalLabel(needed)} goal`;

/** "2026/12/01 to 2026/12/20", both days included in what the reader sees (the end is exclusive). */
export function windowText(from: string, until: string): string {
  return `${date(from)} to ${date(until)}`;
}

/** The counting window a new goal starts with: the event's claim window, else 30 days from now. */
export function defaultWindow(claimFrom: string | null, claimUntil: string | null, now = new Date()): { from: Date; until: Date } {
  const from = claimFrom ? new Date(claimFrom) : now;
  const until = claimUntil ? new Date(claimUntil) : new Date(from.getTime() + DEFAULT_DAYS * 86_400_000);
  return until.getTime() > from.getTime() ? { from, until } : { from, until: new Date(from.getTime() + DEFAULT_DAYS * 86_400_000) };
}

const MESSAGES: Record<string, string> = {
  bad_goal: 'Gifts needed is 1 to 1.000, and counting must end after it starts.',
  goal_taken: 'This event has a goal for that many gifts already. Edit that one, or pick another number.',
  cosmetic_in_goal: 'One of these is in another goal already. Take it out there first, or leave it out here.',
  bad_time: 'Enter a valid start and end.',
  bad_note: 'The note is up to 200 characters.',
  too_many: 'A goal holds up to 20 cosmetics. Take some out.',
  not_found: 'That goal is gone. Reload the page to see what is there now.',
  forbidden: 'You don’t have permission to make this change.',
};

/** What went wrong, in words: the codes of the goal operations, then the server's own message. */
export function goalMessage(err: unknown): string {
  if (!(err instanceof ApiError)) return 'Something went wrong. Nothing was changed.';
  return MESSAGES[err.code] ?? err.message;
}

/** "7 of 10 gifted" for a signed-in viewer's own progress (never above the goal). */
export function progressText(gifts: number, needed: number): string {
  return `${count(Math.min(gifts, needed))} of ${count(needed)} gifted`;
}
