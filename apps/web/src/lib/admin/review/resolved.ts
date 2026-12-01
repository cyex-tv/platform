// What the Resolved tab says about one upload: the decision (public listing and personal use,
// or rejected outright), who made it, when, and the reason given. The state comes from the
// emote; who, when and why from its history (the latest verdict row).
// API slot: once the queue's items carry the decision themselves (decidedBy, decidedAt, reason),
// `decisionOf` can take those instead of a history load per row.
import type { ApprovalState, HistoryEntry } from '../queue';

export type Tone = 'ok' | 'bad' | 'wait';
export type Part = { label: string; value: string; tone: Tone };
export type Decision = {
  /** Rejected or taken down: no approvals to show, one red word. */
  refused: 'Rejected' | 'Taken down' | null;
  parts: Part[];
  by: string | null;
  at: string | null;
  reason: string | null;
};

type Emote = { state: string; approvals?: { publicListing: ApprovalState; personalUse: ApprovalState } | null; createdAt: string };

const VERDICT_ROWS = new Set(['emote.approved', 'emote.approvals_changed', 'emote.rejected', 'emote.taken_down']);
const WORD: Record<ApprovalState, string> = { APPROVED: 'Approved', DENIED: 'Denied', PENDING: 'Pending' };
const TONE: Record<ApprovalState, Tone> = { APPROVED: 'ok', DENIED: 'bad', PENDING: 'wait' };

function reasonIn(json: string | null | undefined): string | null {
  if (!json) return null;
  try {
    const v = JSON.parse(json) as { reason?: unknown };
    return typeof v?.reason === 'string' && v.reason.trim() ? v.reason.trim() : null;
  } catch {
    return null;
  }
}

/** The latest verdict row in a history, or null. */
export function lastVerdict(history: readonly HistoryEntry[] | null | undefined): HistoryEntry | null {
  let best: HistoryEntry | null = null;
  for (const h of history ?? []) if (VERDICT_ROWS.has(h.action) && (!best || h.createdAt > best.createdAt)) best = h;
  return best;
}

export function decisionOf(e: Emote, history?: readonly HistoryEntry[] | null): Decision {
  const row = lastVerdict(history);
  const refused = e.state === 'REJECTED' ? 'Rejected' : e.state === 'TAKEN_DOWN' ? 'Taken down' : null;
  const a = e.approvals;
  const parts: Part[] = refused || !a ? [] : [
    { label: 'Listing', value: WORD[a.publicListing] ?? a.publicListing, tone: TONE[a.publicListing] ?? 'wait' },
    { label: 'Personal', value: WORD[a.personalUse] ?? a.personalUse, tone: TONE[a.personalUse] ?? 'wait' },
  ];
  return { refused, parts, by: row?.actorId ?? null, at: row?.createdAt ?? null, reason: row ? reasonIn(row.after) : null };
}

/** A resolved upload can go back to the queue only while it is still pending somewhere (requeueEmotes takes pending emotes). */
export const canRequeue = (e: { state: string }) => e.state === 'PENDING';
