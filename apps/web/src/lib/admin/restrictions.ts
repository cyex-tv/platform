// Restrictions on an account (uploads, reports and tickets, bug reports, the whole account), as the staff
// account page shows and places them. The API ends a timed one on its own.
import type { RestrictionKind } from '$lib/gql/graphql';

export type HoldKind = `${RestrictionKind}`;

export const HOLDS: { kind: HoldKind; label: string; stopped: string; hint: string; permission: string }[] = [
  { kind: 'UPLOADS', label: 'Uploads', stopped: 'Uploads restricted', hint: 'Can still sign in and manage emote sets.', permission: 'users.restrict_uploads' },
  { kind: 'TICKETS', label: 'Reports and tickets', stopped: 'Reports restricted', hint: 'Can’t report emotes or open tickets.', permission: 'users.restrict_tickets' },
  { kind: 'BUG_REPORTS', label: 'Bug reports', stopped: 'Bug reports restricted', hint: 'Can’t send bug reports.', permission: 'users.restrict_bug_reports' },
  { kind: 'ACCOUNT', label: 'Whole account', stopped: 'Blocked', hint: 'Signs the user out everywhere and blocks sign-in.', permission: 'users.block' },
];

/** What an account's status says about each hold: the flag and, for a timed one, when it ends. */
export type HoldStatus = Partial<Record<'uploadsBlocked' | 'ticketsBlocked' | 'bugReportsBlocked' | 'blocked', boolean>> &
  Partial<Record<'uploadsBlockedUntil' | 'ticketsBlockedUntil' | 'bugReportsBlockedUntil' | 'blockedUntil', string | null>>;

const FIELDS: Record<HoldKind, readonly ['uploadsBlocked' | 'ticketsBlocked' | 'bugReportsBlocked' | 'blocked', 'uploadsBlockedUntil' | 'ticketsBlockedUntil' | 'bugReportsBlockedUntil' | 'blockedUntil']> = {
  UPLOADS: ['uploadsBlocked', 'uploadsBlockedUntil'],
  TICKETS: ['ticketsBlocked', 'ticketsBlockedUntil'],
  BUG_REPORTS: ['bugReportsBlocked', 'bugReportsBlockedUntil'],
  ACCOUNT: ['blocked', 'blockedUntil'],
};

/** Whether `kind` is on for this account now. */
export const holdOn = (status: HoldStatus, kind: HoldKind): boolean => !!status[FIELDS[kind][0]];
/** When `kind` ends, or null for no end (or not on). */
export const holdUntil = (status: HoldStatus, kind: HoldKind): string | null | undefined => status[FIELDS[kind][1]];

export type Duration = '1h' | '1d' | '7d' | '30d' | 'custom' | 'permanent';

export const DURATIONS: { value: Duration; label: string }[] = [
  { value: '1h', label: '1 hour' },
  { value: '1d', label: '1 day' },
  { value: '7d', label: '7 days' },
  { value: '30d', label: '30 days' },
  { value: 'custom', label: 'Custom' },
  { value: 'permanent', label: 'Permanent' },
];

const HOUR = 3_600_000;
const SPANS: Partial<Record<Duration, number>> = { '1h': HOUR, '1d': 24 * HOUR, '7d': 7 * 24 * HOUR, '30d': 30 * 24 * HOUR };

/**
 * When a restriction picked as `d` ends, as an RFC 3339 time for the API; `null` for good.
 * `custom` is a `datetime-local` value (the viewer's time zone). Throws a sentence for the form
 * when a custom end is missing or not in the future.
 */
export function endFor(d: Duration, now: Date, custom = ''): string | null {
  if (d === 'permanent') return null;
  const span = SPANS[d];
  if (span) return new Date(now.getTime() + span).toISOString();
  const at = custom ? new Date(custom) : null;
  if (!at || Number.isNaN(at.getTime())) throw new Error('Choose an end date and time.');
  if (at.getTime() <= now.getTime()) throw new Error('End time must be in the future.');
  if (at.getTime() > now.getTime() + 3650 * 24 * HOUR) throw new Error('Restrictions can last up to 10 years. Choose “Permanent” instead.');
  return at.toISOString();
}

const MINUTE = 60_000;
const DAY = 24 * HOUR;

/** Time left as `2d 4h`, `3h 20m` or `12m`; `under a minute` below that. */
export function timeLeft(ms: number): string {
  if (ms < MINUTE) return 'under a minute';
  const d = Math.floor(ms / DAY);
  const h = Math.floor((ms % DAY) / HOUR);
  const m = Math.floor((ms % HOUR) / MINUTE);
  if (d > 0) return h > 0 ? `${d}d ${h}h` : `${d}d`;
  if (h > 0) return m > 0 ? `${h}h ${m}m` : `${h}h`;
  return `${m}m`;
}

/** How long a restriction was placed for: `7 days`, `1 hour`, `45 minutes`; `permanent` with no end. */
export function lengthWord(createdAt: string, endsAt: string | null | undefined): string {
  if (!endsAt) return 'permanent';
  const ms = Date.parse(endsAt) - Date.parse(createdAt);
  if (!Number.isFinite(ms) || ms <= 0) return '';
  // The end is a moment picked in the form: round to the minute before choosing a unit.
  const mins = Math.round(ms / MINUTE);
  const unit = (n: number, one: string) => `${n} ${one}${n === 1 ? '' : 's'}`;
  if (mins % (24 * 60) === 0) return unit(mins / (24 * 60), 'day');
  if (mins % 60 === 0) return unit(mins / 60, 'hour');
  if (mins < 60) return unit(mins, 'minute');
  return timeLeft(mins * MINUTE);
}

export type HistoryRow = { active: boolean; endsAt?: string | null; liftedAt?: string | null };

/** How a restriction stands now: still running, ran out on its own, or lifted by staff. */
export function standing(r: HistoryRow, now: number): 'running' | 'expired' | 'lifted' {
  if (r.liftedAt) return 'lifted';
  if (r.active && (!r.endsAt || Date.parse(r.endsAt) > now)) return 'running';
  return 'expired';
}

