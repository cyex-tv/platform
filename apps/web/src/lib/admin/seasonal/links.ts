// The Seasonal tab of admin review (ADR 0063): its sections, what a moderator may do with a link
// and why not, and the API's refusals as short sentences. Pure, so they are tested.
import { ApiError } from '$lib/api';
import type { SeasonalLinkFieldsFragment, SeasonalQueueSection } from '$lib/gql/graphql';

export type Link = SeasonalLinkFieldsFragment;
export type Section = 'pending' | 'second' | 'reported' | 'decided';
export type Counts = { pending: number; secondApproval: number; reported: number };

/** Below this score (or with none) a link needs two different moderators (crates/shared/src/seasonal.rs). */
export const SECOND_REVIEW_BELOW = 70;
/** Accounts younger than this are new (the suggestion rule's age). */
export const NEW_ACCOUNT_DAYS = 14;

export const SECTIONS: { value: Section; api: SeasonalQueueSection; label: string; count?: keyof Counts }[] = [
  { value: 'pending', api: 'PENDING', label: 'Pending', count: 'pending' },
  { value: 'second', api: 'SECOND_APPROVAL', label: 'Second approval', count: 'secondApproval' },
  { value: 'reported', api: 'REPORTED', label: 'Reported', count: 'reported' },
  { value: 'decided', api: 'DECIDED', label: 'Decided' },
];

/** The section an address names (`?section=`), Pending when it names none or an unknown one. */
export function sectionOf(raw: string | null): Section {
  return SECTIONS.some((s) => s.value === raw) ? (raw as Section) : 'pending';
}
export const apiSection = (s: Section): SeasonalQueueSection => SECTIONS.find((x) => x.value === s)!.api;

/** Links waiting for someone: the rail's number. */
export const waiting = (c: Counts | null | undefined) => (c ? c.pending + c.secondApproval + c.reported : undefined);

/** Whether a link still belongs in a section after a verdict changed it. */
export function belongs(l: Link, s: Section): boolean {
  if (s === 'pending') return l.state === 'PENDING' && !l.firstReviewer;
  if (s === 'second') return l.state === 'PENDING' && !!l.firstReviewer;
  if (s === 'reported') return l.state !== 'REJECTED' && (!!l.pulledAt || l.openReports > 0);
  return l.state !== 'PENDING';
}

export const isReported = (l: Link) => l.state !== 'REJECTED' && (!!l.pulledAt || l.openReports > 0);

/** The caller made the link or owns its version: another moderator decides it. */
export const isOwn = (l: Link, me: string | null) => !!me && (l.creator?.id === me || l.version?.owner?.id === me);

/** Why Approve is off for this moderator, or null when it may be pressed. */
export function approveBlock(l: Link, me: string | null): string | null {
  if (l.state !== 'PENDING') return null;
  if (isOwn(l, me)) return 'You made this link or own its version, so another moderator reviews it.';
  if (l.needsSecond && l.firstReviewer && l.firstReviewer.id === me) return 'You gave the first approval. A different moderator gives the second.';
  if (!l.versionListed) return 'The version emote isn’t listed yet. Approve its public listing in the review queue first.';
  if (l.fileChanged) return 'The version’s picture changed since the link was made. Reject the link, or change it to send it back to review.';
  return null;
}

/** The Approve button's words: "(1 of 2)" for the first of two approvals, "(2 of 2)" for the second. */
export function approveLabel(l: Link): string {
  if (!l.needsSecond) return 'Approve link';
  return l.firstReviewer ? 'Approve link (2 of 2)' : 'Approve link (1 of 2)';
}

/** What the similarity says, in a word and whether one moderator is enough. */
export function scoreState(score: number | null): { label: string; low: boolean } {
  if (score === null) return { label: 'No score', low: true };
  return score < SECOND_REVIEW_BELOW ? { label: 'Low', low: true } : { label: 'Close match', low: false };
}

/** An account's age in plain words: days under a month, months under a year, then years. */
export function ageText(createdAt: string, now = Date.now()): { text: string; isNew: boolean } {
  const days = Math.max(0, Math.floor((now - Date.parse(createdAt)) / 86_400_000));
  const isNew = days < NEW_ACCOUNT_DAYS;
  if (days < 31) return { text: `${days} ${days === 1 ? 'day' : 'days'}`, isNew };
  if (days < 365) {
    const m = Math.round(days / 30.44);
    return { text: `${m} ${m === 1 ? 'month' : 'months'}`, isNew };
  }
  const y = Math.floor(days / 365.25);
  return { text: `${y} ${y === 1 ? 'year' : 'years'}`, isNew };
}

const MESSAGES: Record<string, string> = {
  own_link: 'You made this link or own its version, so another moderator reviews it.',
  second_moderator_needed: 'You gave the first approval already. A different moderator has to give the second.',
  version_not_listed: 'The version emote isn’t listed yet. Approve its public listing first.',
  version_file_changed: 'The version’s picture changed since the link was made, so it can’t be approved as it is.',
  link_not_pending: 'Someone decided this link already.',
  link_not_reported: 'This link has no open reports any more.',
  signed_out: 'You’re signed out.',
  forbidden: 'You don’t have permission for that.',
  not_found: 'That isn’t there any more.',
};

/** A refusal from the API as one short sentence; the server's own words for the codes not listed here. */
export function seasonalMessage(err: unknown): string {
  const code = err instanceof ApiError ? err.code : (err as { code?: unknown } | null)?.code;
  if (typeof code === 'string' && MESSAGES[code]) return MESSAGES[code];
  const msg = err instanceof Error ? err.message : '';
  return msg || 'That didn’t work. Try again.';
}

/** The code of an API refusal, or null. */
export const codeOf = (err: unknown): string | null => {
  const c = (err as { code?: unknown } | null)?.code;
  return typeof c === 'string' ? c : null;
};

/** Whether a verdict's button is there and on for this moderator (the keys follow the same rule). */
export function verdictOpen(l: Link, v: 'approve' | 'reject' | 'keep' | 'pull', me: string | null): boolean {
  if (isOwn(l, me)) return false;
  const reported = isReported(l);
  if (v === 'keep' || v === 'pull') return reported;
  if (reported) return false;
  if (v === 'reject') return l.state !== 'REJECTED';
  return l.state === 'PENDING' && approveBlock(l, me) === null;
}
