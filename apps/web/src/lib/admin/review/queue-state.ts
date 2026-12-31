// What the review queue shows after a verdict, and the dialog's title: pure, so they are tested.
import { count, iso } from '$lib/format';
import type { EmoteFieldsFragment } from '$lib/gql/graphql';
import { decisionOf, partsOf, settle, tooWideForPersonal, type Action, type Approvals, type Decision, type Mode } from '$lib/admin/queue';

export type Card = EmoteFieldsFragment & { approvals?: Approvals | null; frameCount?: number | null };

/** How many frames an animated upload has, '' for a still one. The queue says it wherever one can be approved: a frame can go by too fast to see, or come late. */
export const framesText = (e: Pick<Card, 'animated' | 'frameCount'>): string => (e.animated && e.frameCount ? `${count(e.frameCount)} ${e.frameCount === 1 ? 'frame' : 'frames'}` : '');

type Counts = { pending: number; public: number; limited: number; personal: number };
type Queue = { items: { id: string }[]; total: number; counts: Counts };

/** Whether a verdict takes the upload out of the tab shown. */
export const leaves = (a: Action, mode: Mode) => (mode === 'personal' ? partsOf(a).personal : partsOf(a).main);

/** What the cards show after a verdict, before the next load (Approve both on a wide emote: personal use denied). */
export function localDecision(a: Action, e: Card): Decision | null {
  const d = decisionOf(a);
  if (d && a === 'both' && tooWideForPersonal(e)) return { listing: 'APPROVE', personal: 'DENY' };
  return d;
}

/** The loaded queue after a verdict was sent: what leaves this tab is gone, counts drop, the rest shows its new approvals. */
export function shrinkQueue<Q extends Queue>(q: Q, es: Card[], a: Action, mode: Mode, resolved: boolean): Q {
  const out = new Set(es.map((e) => e.id));
  const x = partsOf(a);
  const main = x.main ? es : [];
  const pub = main.filter((e) => !e.flags.private).length;
  const pers = x.personal ? es.filter((e) => e.approvals?.personalUse === 'PENDING').length : 0;
  const c = resolved ? q.counts : { pending: Math.max(0, q.counts.pending - main.length), public: Math.max(0, q.counts.public - pub), limited: Math.max(0, q.counts.limited - (main.length - pub)), personal: Math.max(0, q.counts.personal - pers) };
  if (!leaves(a, mode)) return { ...q, counts: c, items: q.items.map((e) => (out.has(e.id) ? { ...e, approvals: settle((e as Card).approvals, localDecision(a, e as Card)) } : e)) };
  const inTab = mode === 'personal' ? es.length : main.length;
  return { ...q, items: q.items.filter((e) => !out.has(e.id)), total: Math.max(0, q.total - inTab), counts: c };
}

/** The reason dialog's title for the verdict being asked about. */
export function reasonTitle(asking: { es: Card[]; action: Action } | null): string {
  if (!asking) return 'Reason';
  const n = asking.es.length;
  const what = n === 1 ? iso(asking.es[0].name) : `${count(n)} uploads`;
  return asking.action === 'delete' ? `Delete ${what}` : asking.action === 'deny-listing' ? `Deny public listing for ${what}` : `Deny personal use for ${what}`;
}
