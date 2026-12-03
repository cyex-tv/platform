// The review queue's verdicts, as the queue offers them (owner feedback, 2026/12):
//   - The main queue decides the public listing. Approve (the listing alone, approveEmote) is the
//     primary action, Reject the other one. "Approve both" (listing and personal use,
//     reviewApprovals) stays available but quieter. An emote wider than 3:1 can still take it: the
//     API lists it and denies personal use (personal_too_wide), which the bar says inline.
//   - The rarer single decisions (personal use only, deny the listing, deny personal use) sit in
//     a "More" menu.
//   - The personal-use queue decides personal use only: Approve and Deny.
// A reason is never required: a rejection or a denial asks for one, with ready reasons, and
// goes out without one when none is given.
import { actionsFor, tooWideForPersonal, type Action, type Mode, type Reviewer } from '../queue';

export type Verdicts = {
  /** The one primary button (Approve). */
  primary: Action | null;
  /** The negative action beside it (Reject, or Deny in the personal queue). */
  negative: Action | null;
  /** Shown, but quieter than the primary (Approve both). */
  quiet: Action | null;
  /** In the More menu. */
  more: Action[];
};

const NONE: Verdicts = { primary: null, negative: null, quiet: null, more: [] };

/** What a reviewer gets in a queue, laid out for the action bar. */
export function verdictsFor(mode: Mode, r: Reviewer): Verdicts {
  const can = actionsFor(mode, r);
  if (!can.length) return NONE;
  if (mode === 'personal') return { primary: 'personal', negative: 'deny-personal', quiet: null, more: [] };
  const has = (a: Action) => can.includes(a);
  return {
    primary: has('listing') ? 'listing' : null,
    negative: has('reject') ? 'reject' : null,
    quiet: has('both') ? 'both' : null,
    more: (['personal', 'deny-listing', 'deny-personal'] as const).filter(has),
  };
}

/** Every action the bar offers, in order. */
export const allOf = (v: Verdicts): Action[] => [v.primary, v.quiet, v.negative, ...v.more].filter((a): a is Action => !!a);

/** The name on a button or a menu item. */
export function verdictLabel(a: Action, mode: Mode = 'main'): string {
  switch (a) {
    case 'listing':
      return 'Approve';
    case 'both':
      return 'Approve both';
    case 'personal':
      return mode === 'personal' ? 'Approve personal use' : 'Approve personal use only';
    case 'deny-listing':
      return 'Deny public listing';
    case 'deny-personal':
      return 'Deny personal use';
    case 'reject':
      return 'Reject';
  }
}

/** One line under a button, or in its tooltip: what it decides. */
export function verdictHint(a: Action, mode: Mode = 'main'): string {
  switch (a) {
    case 'listing':
      return 'Public listing only';
    case 'both':
      return 'Public listing and personal use';
    case 'personal':
      return mode === 'personal' ? 'Personal use' : 'Personal use, listing stays pending';
    case 'deny-listing':
      return 'Keeps it unlisted';
    case 'deny-personal':
      return 'Not usable as a personal emote';
    case 'reject':
      return 'Refuses the upload';
  }
}

/** What a toast says afterwards: "pupHmm approved." */
export function verdictDone(a: Action): string {
  switch (a) {
    case 'listing':
      return 'approved';
    case 'both':
      return 'approved for listing and personal use';
    case 'personal':
      return 'approved for personal use';
    case 'deny-listing':
      return 'denied public listing';
    case 'deny-personal':
      return 'denied personal use';
    case 'reject':
      return 'rejected';
  }
}

/** The key for an action, shown as a hint on the button. */
export function keyOf(a: Action, mode: Mode = 'main'): string | null {
  if (mode === 'personal') return a === 'personal' ? 'A' : a === 'deny-personal' ? 'D' : null;
  switch (a) {
    case 'listing':
      return 'A';
    case 'both':
      return 'B';
    case 'reject':
      return 'R';
    case 'personal':
      return 'P';
    case 'deny-listing':
      return 'D';
    case 'deny-personal':
      return 'N';
  }
}

/**
 * The action a key stands for, or null: A approve, B approve both, R reject, P personal use only,
 * D deny the listing, Shift+P deny personal use (A approves and D or R denies in the personal
 * queue). N is not a verdict: it moves to the next upload (review-keys.ts).
 */
export function actionOfKey(key: string, mode: Mode, r: Reviewer, shift = false): Action | null {
  const k = key.toLowerCase();
  const v = verdictsFor(mode, r);
  const offered = allOf(v);
  let want: Action | null = null;
  if (shift) want = mode === 'main' && k === 'p' ? 'deny-personal' : null;
  else if (mode === 'personal') want = k === 'a' ? 'personal' : k === 'd' || k === 'r' ? 'deny-personal' : null;
  else want = k === 'a' ? 'listing' : k === 'b' ? 'both' : k === 'r' ? 'reject' : k === 'p' ? 'personal' : k === 'd' ? 'deny-listing' : null;
  return want && offered.includes(want) ? want : null;
}

/** The inline note on "Approve both" for an emote it can't fully approve, or null. */
export const PERSONAL_DENIED_WIDE = 'Personal use will be denied: too wide';
export function bothNote(e: Parameters<typeof tooWideForPersonal>[0]): string | null {
  return tooWideForPersonal(e) ? PERSONAL_DENIED_WIDE : null;
}

/** A rejection or a denial opens the reason dialog (the reason itself is optional). */
export const asksReason = (a: Action) => a === 'reject' || a === 'deny-listing' || a === 'deny-personal';

/** The reason to send: trimmed, or undefined when none was given. */
export function reasonOrNone(reason: string | null | undefined): string | undefined {
  const t = (reason ?? '').trim();
  return t ? t : undefined;
}

/** The `reason` argument a rejection sends: the trimmed reason, or null for none (never ""). */
export function reasonArg(reason: string | null | undefined): string | null {
  return reasonOrNone(reason) ?? null;
}
