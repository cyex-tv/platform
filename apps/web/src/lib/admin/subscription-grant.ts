// Giving an account subscription days from the staff account page (subscriptions.grant, ADR 0055).
import { ApiError } from '$lib/api';
import { parseCount, staffMessage } from '$lib/shop/shop';

export const GRANT_DAYS_MAX = 3650;
export const GRANT_REASON_MAX = 500;
/** The quick picks beside the days field. */
export const GRANT_PICKS = [30, 90, 365];

/** The days as typed ("30" or the site's "1.000"); null when they are not a whole number from 1 to 3.650. */
export function grantDays(raw: string): number | null {
  const n = parseCount(raw);
  return Number.isInteger(n) && n >= 1 && n <= GRANT_DAYS_MAX ? n : null;
}

const GRANT: Record<string, string> = {
  bad_days: 'Enter 1 to 3.650 days.',
  bad_reason: 'Enter a reason between 1 and 500 characters.',
  not_found: 'That account wasn’t found.',
  forbidden: 'You don’t have permission to give subscription time.',
  subscription_limit_reached: 'They already have the most time that can be queued. Try again when some of it has run.',
};

/** The sentence for a failed grant. */
export function grantMessage(err: unknown): string {
  if (err instanceof ApiError && GRANT[err.code]) return GRANT[err.code];
  return staffMessage(err);
}
