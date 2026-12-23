// Staff-made API tokens (ADR 0091) in words, for their owner and for staff.
import { date, dateTime } from '$lib/format';

type Token = { createdAt: string; expiresAt?: string | null; expired: boolean; revealedAt?: string | null; lastUsedAt?: string | null };

/** When it ends: `No expiry`, `Expires 2027/01/31, 14:05` or `Expired 2027/01/31`. */
export function endText(t: Pick<Token, 'expiresAt' | 'expired'>): string {
  if (!t.expiresAt) return 'No expiry';
  return t.expired ? `Expired ${date(t.expiresAt)}` : `Expires ${dateTime(t.expiresAt)}`;
}

/** Whether it is in use: not shown yet, never used, or the day it was last used. */
export function useText(t: Pick<Token, 'revealedAt' | 'lastUsedAt'>): string {
  if (!t.revealedAt) return 'Not shown yet';
  return t.lastUsedAt ? `Last used ${date(t.lastUsedAt)}` : 'Never used';
}

/** The line under a token's name in your account. */
export const tokenHint = (t: Token) => `${endText(t)} · Created ${date(t.createdAt)} · ${useText(t)}`;

/** The end picked in the staff form, as the API takes it: null for never. Throws the reason it can't. */
export function endOf(never: boolean, local: string, now = new Date()): string | null {
  if (never) return null;
  const at = local ? new Date(local) : null;
  if (!at || Number.isNaN(at.getTime())) throw new Error('Choose when the token expires.');
  if (at.getTime() <= now.getTime()) throw new Error('The expiry must be in the future.');
  return at.toISOString();
}
