// What the shop admin's code batches say about themselves, pure so it is tested (ADR 0016, ADR 0047).

import { siteUrl } from '$lib/api';

type Batch = {
  codeCount: number;
  usesPerCode: number;
  redemptions: number;
  expiresAt?: string | null;
  disabledAt?: string | null;
  maxUses?: number | null;
  status?: string | null;
};

export type BatchState = 'Active' | 'Disabled' | 'Expired' | 'Scheduled' | 'Used up';

const STATUS: Record<string, BatchState> = {
  ACTIVE: 'Active',
  DISABLED: 'Disabled',
  EXPIRED: 'Expired',
  SCHEDULED: 'Scheduled',
  USED_UP: 'Used up',
};

/** A batch's state: the API's `status` when it has one, else disabled wins over expired. */
export function batchState(b: Pick<Batch, 'expiresAt' | 'disabledAt' | 'status'>, now = Date.now()): BatchState {
  if (b.status && STATUS[b.status]) return STATUS[b.status];
  if (b.disabledAt) return 'Disabled';
  if (b.expiresAt && Date.parse(b.expiresAt) <= now) return 'Expired';
  return 'Active';
}

/** How many redemptions the batch allows in all (its total limit when lower), how many were used and how many are left (never below 0). */
export function batchUsage(b: Pick<Batch, 'codeCount' | 'usesPerCode' | 'redemptions' | 'maxUses'>): { total: number; used: number; left: number } {
  const all = b.codeCount * b.usesPerCode;
  const total = b.maxUses != null ? Math.min(all, b.maxUses) : all;
  return { total, used: b.redemptions, left: Math.max(0, total - b.redemptions) };
}

/** The generator's readable alphabet, as the API's: no 0, 1, I, L or O. */
export const CODE_ALPHABET = 'ABCDEFGHJKMNPQRSTUVWXYZ23456789';
/** A code, generated or typed, is one string of 6 to 12 characters (ADR 0059); a prefix counts in it. */
export const LENGTH_MIN = 6;
export const LENGTH_MAX = 12;
export const LENGTH_DEFAULT = 10;
/** Random characters a generated code keeps whatever its prefix, so the longest prefix is 6. */
export const RANDOM_MIN = 6;
export const PREFIX_MAX = LENGTH_MAX - RANDOM_MIN;
/** Random characters after a prefix by default (the API's own default, ADR 0059). */
export const RANDOM_AFTER_PREFIX = 8;
/** The length a code gets by default: 10 without a prefix, else the prefix and 8 random characters, up to 12. */
export const defaultLength = (prefixLength: number): number => (prefixLength ? Math.min(LENGTH_MAX, prefixLength + RANDOM_AFTER_PREFIX) : LENGTH_DEFAULT);

/** A length dragged or typed, made whole and kept between 6 and 12. */
export const clampLength = (n: number): number => (Number.isFinite(n) ? Math.max(LENGTH_MIN, Math.min(LENGTH_MAX, Math.round(n))) : LENGTH_DEFAULT);

/** Fills `out` with random bytes: the browser's (and node's) crypto. */
export type RandomBytes = (out: Uint8Array<ArrayBuffer>) => Uint8Array;
const cryptoBytes: RandomBytes = (out) => globalThis.crypto.getRandomValues(out);

/**
 * An example of what the generator makes, for the creator's preview: the prefix, then random characters from
 * the alphabet up to `length`. The real codes are made by the server when the batch is created. Bytes of 248
 * and over are drawn again (248 = 8 × 31), so every character is equally likely.
 */
export function exampleCode(prefix: string, length: number, random: RandomBytes = cryptoBytes): string {
  const p = prefix.trim().toUpperCase().slice(0, PREFIX_MAX);
  const n = Math.max(0, clampLength(length) - p.length);
  let out = '';
  while (out.length < n) {
    for (const b of random(new Uint8Array(n * 2))) {
      if (b >= 248) continue;
      out += CODE_ALPHABET[b % 31];
      if (out.length === n) break;
    }
  }
  return p + out;
}

/** The link that shares a code: /redeem?code=XXXX on the site's own address (PUBLIC_SITE_URL). Opening it fills the code in; nothing is redeemed until Redeem is pressed. */
export function redeemLink(code: string, origin: string = siteUrl()): string {
  return `${origin.replace(/\/+$/, '')}/redeem?code=${encodeURIComponent(code.trim())}`;
}

/** A code cut into groups for reading it out (10 -> 5 5, 12 -> 4 4 4, 6 -> 3 3). Only for showing: the code has no spaces or dashes. */
export function codeGroups(code: string): string[] {
  const n = code.length;
  if (n <= 5) return [code];
  const size = n % 4 === 0 ? 4 : n % 5 === 0 ? 5 : n % 3 === 0 ? 3 : 4;
  const out: string[] = [];
  for (let i = 0; i < n; i += size) out.push(code.slice(i, i + size));
  return out;
}

/** Random bits in a generated code of `length` characters after a prefix of `prefixLength`. */
export function codeBits(length: number, prefixLength = 0): number {
  return Math.floor(Math.max(0, length - prefixLength) * Math.log2(CODE_ALPHABET.length));
}

/** A custom code as staff type it, upper-cased; null unless it is 6 to 12 letters and digits, one string. */
export function customCode(raw: string): string | null {
  const c = raw.trim().toUpperCase();
  return /^[A-Z0-9]{6,12}$/.test(c) ? c : null;
}

/** What is wrong with a typed code, saying how to fix it; null when it is fine. `live`: only what typing more can't fix. */
export function customProblem(raw: string, live = false): string | null {
  const c = raw.trim().toUpperCase();
  if (!c) return live ? null : 'Type a code, or untick “Use my own code” to generate them.';
  if (/[\s-]/.test(c)) return 'Take out spaces and dashes: a code is one string.';
  const bad = [...new Set(c.replace(/[A-Z0-9]/g, ''))];
  if (bad.length) return `Take out ${bad.map((x) => `“${x}”`).join(' ')}. Use letters A to Z and digits only.`;
  if (c.length > LENGTH_MAX) return `Make it ${LENGTH_MAX} characters or shorter.`;
  if (c.length < LENGTH_MIN) return live ? null : `Make it at least ${LENGTH_MIN} characters long.`;
  return null;
}

/** What is wrong with a prefix for codes of `length` characters; null when it is fine (empty is fine). */
export function prefixProblem(raw: string, length: number): string | null {
  const p = raw.trim();
  if (!/^[A-Za-z0-9]*$/.test(p)) return 'Use letters and digits only.';
  if (p.length > PREFIX_MAX) return `Keep the prefix to ${PREFIX_MAX} characters.`;
  if (p.length + RANDOM_MIN > length) return `Make the codes ${p.length + RANDOM_MIN} characters or longer: a prefix leaves ${RANDOM_MIN} random ones.`;
  return null;
}

/** "30 days", "1 day". */
export function daysText(days: number): string {
  return `${days} ${days === 1 ? 'day' : 'days'}`;
}

/** The most days a batch gives: with the payment step skipped (subscriptions.grant), and as a free trial. */
export const DAYS_MAX = 3650;
export const TRIAL_DAYS_MAX = 1000;

/** The days field's mistake, or null. Without the skip a batch is a free trial, which takes at most 1.000 days. */
export function daysProblem(days: number | null, skipCheckout: boolean): string | null {
  if (days === null) return null;
  if (Number.isNaN(days) || days < 1 || days > DAYS_MAX) return 'Enter 1 to 3.650 days, or leave it empty.';
  if (!skipCheckout && days > TRIAL_DAYS_MAX) return 'A free trial takes at most 1.000 days. Skip the payment step for more.';
  return null;
}

/** How a batch with subscription days is redeemed: a free trial (Polar checkout), or at once; null without days or with a Paddle checkout. */
export function daysKind(b: { subscriptionDays?: number | null; requiresCheckout?: boolean; skipCheckout?: boolean }): 'Free trial' | 'No checkout' | null {
  if (!b.subscriptionDays || b.requiresCheckout) return null;
  return b.skipCheckout ? 'No checkout' : 'Free trial';
}

/** Whether "Auto-renew after the trial" applies: only a free trial (days, payment step not skipped, no Paddle checkout). */
export const renewalApplies = (hasDays: boolean, skipCheckout: boolean, requiresCheckout: boolean): boolean => hasDays && !skipCheckout && !requiresCheckout;

/** A batch whose trial won't renew: the API says `autoRenew: false`, which only trial codes can have. */
export const noRenew = (b: { autoRenew?: boolean | null; subscriptionDays?: number | null; requiresCheckout?: boolean; skipCheckout?: boolean }): boolean =>
  b.autoRenew === false && renewalApplies(!!b.subscriptionDays, !!b.skipCheckout, !!b.requiresCheckout);

type Gives = { itemName?: string | null; eventIds?: readonly unknown[] | null; badgeIds?: readonly unknown[] | null; paintIds?: readonly unknown[] | null; subscriptionDays?: number | null };

/** What a code gives, in a few words: "Item + 2 badges + 30 days of subscription". */
export function givesText(b: Gives): string {
  const n = (k: number, one: string, many: string) => (k ? `${k} ${k === 1 ? one : many}` : '');
  return (
    [
      b.itemName ?? '',
      n(b.eventIds?.length ?? 0, 'event set', 'event sets'),
      n(b.badgeIds?.length ?? 0, 'badge', 'badges'),
      n(b.paintIds?.length ?? 0, 'paint', 'paints'),
      b.subscriptionDays ? `${daysText(b.subscriptionDays)} of subscription` : '',
    ]
      .filter(Boolean)
      .join(' + ') || 'Nothing'
  );
}

const csvCell = (v: string | number | null | undefined): string => {
  const s = v == null ? '' : String(v);
  // Quote anything with a comma, quote or line break; and keep spreadsheets from reading a cell as a formula.
  const safe = /^[=+\-@\t\r]/.test(s) ? `'${s}` : s;
  return /[",\r\n]/.test(safe) ? `"${safe.replace(/"/g, '""')}"` : safe;
};

type CsvBatch = Gives & { id: string; name: string; usesPerCode: number; startsAt?: string | null; expiresAt?: string | null; requiresCheckout?: boolean };

/** A new batch's codes as CSV: one row per code with what it gives and when it works. */
export function codesCsv(b: CsvBatch, codes: readonly string[]): string {
  const head = ['code', 'batch', 'batch_id', 'gives', 'uses_per_code', 'starts_at', 'expires_at', 'checkout'];
  const rows = codes.map((c) => [c, b.name, b.id, givesText(b), b.usesPerCode, b.startsAt ?? '', b.expiresAt ?? '', b.requiresCheckout ? 'yes' : 'no']);
  return `${[head, ...rows].map((r) => r.map(csvCell).join(',')).join('\r\n')}\r\n`;
}
