// What the shop admin's code batches say about themselves, pure so it is tested (ADR 0016, ADR 0047).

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
export const LENGTH_MIN = 8;
export const LENGTH_MAX = 32;

/** What a generated code looks like, for the form's preview: `PREFIX-XXXX-XXXX-XXXX`. */
export function codeShape(prefix: string, length: number): string {
  const n = Math.max(0, Math.min(LENGTH_MAX, Math.floor(length) || 0));
  const body = 'X'.repeat(n).match(/.{1,4}/g)?.join('-') ?? '';
  const p = prefix.trim().toUpperCase();
  return p ? `${p}-${body}` : body;
}

/** Random bits in a generated code of `length` characters. */
export function codeBits(length: number): number {
  return Math.floor(length * Math.log2(CODE_ALPHABET.length));
}

/** A custom code as staff type it: upper case; null when it isn't 4 to 32 letters, digits or dashes. */
export function customCode(raw: string): string | null {
  const c = raw.trim().toUpperCase();
  return /^[A-Z0-9-]{4,32}$/.test(c) && c.replace(/-/g, '').length >= 4 ? c : null;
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

// The make-a-batch form in two steps: what the codes give, then how they look, how often they
// work and when. Each field belongs to one step; a step's mistakes show once that step was tried.
export const BATCH_STEPS = [
  { label: 'What it grants', fields: ['name', 'days', 'gives', 'price'] },
  { label: 'Limits and dates', fields: ['own', 'prefix', 'amount', 'length', 'uses', 'maxUses', 'perAccount', 'starts', 'expires', 'note'] },
] as const;
/** The fields behind the collapsed "Code format" line: a mistake in one opens it. */
export const FORMAT_FIELDS: readonly string[] = ['own', 'prefix', 'amount', 'length'];

type Problems = Record<string, string | null>;

/** Which step a field is on (the last one for a field nobody listed, so it is never skipped). */
export function stepOf(field: string): number {
  const i = BATCH_STEPS.findIndex((s) => (s.fields as readonly string[]).includes(field));
  return i < 0 ? BATCH_STEPS.length - 1 : i;
}

/** The mistakes to show: only those on steps already tried (Next or Create pressed there). */
export function shownProblems<T extends Problems>(all: T, tried: readonly boolean[]): T {
  return Object.fromEntries(Object.entries(all).map(([k, v]) => [k, tried[stepOf(k)] ? v : null])) as T;
}

/** The first step with a mistake up to and including `upTo`, or -1 when they are all fine. */
export function firstBadStep(all: Problems, upTo = BATCH_STEPS.length - 1): number {
  for (let i = 0; i <= upTo; i++) if (Object.entries(all).some(([k, v]) => v && stepOf(k) === i)) return i;
  return -1;
}

/** The collapsed "Code format" line: the shape, how many, and how hard to guess. */
export function formatLine(custom: boolean, shape: string, amount: number, length: number): string {
  if (custom) return `${shape} · one code, typed by you`;
  const n = Number.isFinite(amount) && amount > 0 ? amount : 0;
  return `${shape} · ${n === 1 ? '1 code' : `${String(n).replace(/\B(?=(\d{3})+(?!\d))/g, '.')} codes`} · ${codeBits(length || 0)} random bits each`;
}
