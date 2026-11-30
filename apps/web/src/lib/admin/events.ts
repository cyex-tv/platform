// The admin events pages' pure parts: the slug suggested from a title, the claim window as days,
// the words for each error code and each way a set was earned.
import { ApiError } from '$lib/api';

export const SLUG_MAX = 48;
export const TITLE_MAX = 64;
export const DESCRIPTION_MAX = 1000;
export const LIST_MAX = 1000;

/** A slug from a title: lower case letters, digits and single dashes, at most 48, none at the ends. */
export function slugify(title: string): string {
  return title
    .normalize('NFKD')
    .replace(/[\u0300-\u036f]/g, '')
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, '-')
    .replace(/^-+/, '')
    .slice(0, SLUG_MAX)
    .replace(/-+$/, '');
}

export const validSlug = (s: string): boolean => s.length >= 1 && s.length <= SLUG_MAX && /^[a-z0-9]+(?:-+[a-z0-9]+)*$/.test(s);

const pad = (n: number) => String(n).padStart(2, '0');
const dayOf = (d: Date) => `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}`;

/** `YYYY-MM-DD` to the start of that day in the reader's time zone, as RFC 3339; null for nothing. */
export function dayStart(day: string): string | null {
  const m = /^(\d{4})-(\d{2})-(\d{2})$/.exec(day);
  return m ? new Date(Number(m[1]), Number(m[2]) - 1, Number(m[3])).toISOString() : null;
}

/** The claim window closes after the whole last day: the start of the day after it. */
export function dayEnd(day: string): string | null {
  const m = /^(\d{4})-(\d{2})-(\d{2})$/.exec(day);
  return m ? new Date(Number(m[1]), Number(m[2]) - 1, Number(m[3]) + 1).toISOString() : null;
}

/** The day a claim window opens, as `YYYY-MM-DD` ('' for none). */
export function fromDay(iso: string | null | undefined): string {
  const d = iso ? new Date(iso) : null;
  return d && !Number.isNaN(d.getTime()) ? dayOf(d) : '';
}

/** The last day a claim window is open (the closing time is the start of the day after). */
export function untilDay(iso: string | null | undefined): string {
  const d = iso ? new Date(iso) : null;
  return d && !Number.isNaN(d.getTime()) ? dayOf(new Date(d.getTime() - 1)) : '';
}

const MESSAGES: Record<string, string> = {
  bad_slug: 'The address is 1 to 48 lowercase letters, digits and dashes, not starting or ending with a dash.',
  slug_taken: 'Another event uses that address.',
  bad_time: 'The claim window must end after it starts.',
  bad_event_state: 'An event goes from draft to live to ended, never back.',
  event_has_holders: 'People hold this event’s set, so it can’t be deleted. End the event instead.',
  bad_role: 'That role doesn’t exist.',
  bad_name: 'Enter a title of 1 to 64 characters.',
  bad_capacity: 'The set holds 1 to 100 emotes.',
  bad_cosmetics: 'One of the badges or paints doesn’t exist.',
  not_found: 'Not found. It may have been deleted.',
  forbidden: 'You don’t have permission for that.',
};

/** What went wrong, in words: the codes of the event operations, then the server's own message. */
export function eventMessage(err: unknown): string {
  if (!(err instanceof ApiError)) return 'Something went wrong. Nothing was changed.';
  return MESSAGES[err.code] ?? err.message;
}

export type EventState = 'DRAFT' | 'LIVE' | 'ENDED';
export const STATE_LABEL: Record<EventState, string> = { DRAFT: 'Draft', LIVE: 'Live', ENDED: 'Ended' };

const SOURCE_LABEL: Record<string, string> = { GRANT: 'Granted', LIST: 'List grant', CODE: 'Code', CLAIM: 'Claimed' };
export const sourceLabel = (s: string): string => SOURCE_LABEL[s] ?? s;
