// Verdicts waiting out their undo time (ADR 0024), and how each is sent. The page says where focus goes
// (`leave`, `restored`) and what to clear (`onbatch`); this holds the timers, the last verdict (shown with
// its Undo by LastVerdict, never as a toast over the next upload's buttons) and the calls. Each call says
// what was on screen (`seen`), so the API refuses a verdict on an upload that changed meanwhile; that one can
// then be read again on its own (`reread`).
import { onDestroy } from 'svelte';
import { SvelteMap } from 'svelte/reactivity';
import { gql } from '$lib/api';
import { count, iso } from '$lib/format';
import { APPROVE, REJECT, REQUEUE_EMOTES, REVIEW_APPROVALS, REVIEW_EMOTES } from '$lib/queries';
import { fail, notify } from '$lib/tool/notices.svelte';
import { batchSummary, changedSince } from '$lib/admin/bulk';
import { approveFailure, approvalsInput, decisionOf, partsOf, toEnd, type Action, type Mode } from '$lib/admin/queue';
import { asksReason, reasonArg, verdictDone } from './actions';
import { leaves, shrinkQueue, type Card } from './queue-state';
import { seenArgs, seenInput, seenOf, type Seen } from './seen';

export const UNDO_MS = 5000;

/** `seen`: the uploads as they were on screen when this was decided. */
export type Waiting = { es: Card[]; seen: Seen[]; action: Action; reason?: string; uuid: string; timer: ReturnType<typeof setTimeout>; last: Last };
/** What was decided last: `ok` approved, `no` rejected or denied, `back` taken back. */
export type Last = { id: number; text: string; tone: 'ok' | 'no' | 'back'; at: number };
type Outcome = { done: readonly string[]; failed: readonly { id: string; code: string; message: string }[] };
type Queue = { items: { id: string }[]; total: number; counts: { pending: number; public: number; limited: number; personal: number } };

const keepalive: typeof fetch = (input, init) => fetch(input, { ...init, keepalive: true });

/** One call for a verdict: Approve by approveEmote (one) or reviewEmotes (many), Reject by rejectEmote or reviewEmotes, the rest by reviewApprovals. */
export async function callVerdict(w: Pick<Waiting, 'seen' | 'action' | 'reason' | 'uuid'>, how: typeof fetch): Promise<Outcome> {
  const idList = w.seen.map((e) => e.id);
  const seen = w.seen.map(seenInput);
  if (w.action === 'listing' && idList.length === 1) {
    await gql(APPROVE, { id: idList[0], ...seenArgs(w.seen[0]) }, how);
    return { done: idList, failed: [] };
  }
  if (w.action === 'listing') return (await gql(REVIEW_EMOTES, { ids: idList, verdict: 'APPROVE', seen }, how)).reviewEmotes;
  if (w.action === 'reject' && idList.length === 1) {
    await gql(REJECT, { id: idList[0], reason: reasonArg(w.reason), ...seenArgs(w.seen[0]) }, how);
    return { done: idList, failed: [] };
  }
  if (w.action === 'reject') return (await gql(REVIEW_EMOTES, { ids: idList, verdict: 'REJECT', reason: reasonArg(w.reason), seen }, how)).reviewEmotes;
  return (await gql(REVIEW_APPROVALS, { ids: idList, input: approvalsInput(decisionOf(w.action)!, w.reason), seen, idempotencyKey: w.uuid }, how)).reviewApprovals;
}

type Deps<Q extends Queue> = {
  mode: () => Mode;
  resolved: () => boolean;
  data: () => Q | null | undefined;
  set: (q: Q) => void;
  reload: () => void;
  /** Reads one upload again and shows it: a verdict on it was refused, because it changed since it was on screen. */
  reread: (id: string) => void;
  /** A verdict reached the server (or was taken back): the counts around the queue are stale. */
  changed?: () => void;
  /** Uploads leaving the view: the current one moves on to what follows. */
  leave: (ids: string[]) => void;
  /** A verdict on many: the selection is spent. */
  onbatch: () => void;
  /** A verdict taken back: the uploads are in the queue again. */
  restored: (ids: string[]) => void;
};

export function createVerdicts<Q extends Queue>(d: Deps<Q>) {
  const waiting = new SvelteMap<string, Waiting>();
  let batchSeq = 0;
  let lastSeq = 0;
  let said = $state.raw<Last | null>(null);
  /** The verdict Undo takes back, and what happened last (that verdict, or an earlier one taken back since). */
  const next = $derived([...waiting.values()].pop()?.last ?? null);
  const last = $derived(next && next.id > (said?.id ?? 0) ? next : (said ?? next));

  /** A verdict on one upload or the picked ones: they leave at once, one Undo for all, sent after UNDO_MS. */
  function decide(es: Card[], action: Action, reason?: string) {
    if (!es.length || es.some((e) => waiting.has(e.id))) return;
    const key = es.length === 1 ? es[0].id : `batch-${++batchSeq}`;
    if (es.length > 1) d.onbatch();
    if (leaves(action, d.mode())) d.leave(es.map((e) => e.id));
    const n = es.length;
    const what = n === 1 ? iso(es[0].name) : `${count(n)} uploads`;
    const now: Last = { id: ++lastSeq, text: `${what} ${verdictDone(action)}`, tone: asksReason(action) ? 'no' : 'ok', at: performance.now() };
    waiting.set(key, { es, seen: es.map(seenOf), action, reason, uuid: crypto.randomUUID(), last: now, timer: setTimeout(() => void send(key), UNDO_MS) });
  }

  async function send(key: string, leaving = false) {
    const w = waiting.get(key);
    if (!w) return;
    clearTimeout(w.timer);
    try {
      const out = await callVerdict(w, leaving ? keepalive : fetch);
      waiting.delete(key);
      d.changed?.();
      if (out.failed.length && !leaving) {
        if (w.es.length === 1 && changedSince(out.failed[0].code, out.failed[0].message)) return refused(w.es[0], out.failed[0].message);
        notify(w.es.length === 1 ? `${iso(w.es[0].name)}: ${out.failed[0].message || 'not saved.'}` : batchSummary(out, verdictDone(w.action)), true);
        d.reload();
        return;
      }
      if (w.last.id > (said?.id ?? 0)) said = w.last;
      const q = d.data();
      if (q) d.set(shrinkQueue(q, w.es.filter((e) => out.done.includes(e.id)), w.action, d.mode(), d.resolved()));
    } catch (err) {
      waiting.delete(key);
      if (leaving) return;
      const { code, message } = (err ?? {}) as { code?: string; message?: string };
      if (code === 'signed_out') fail(err);
      else if (w.es.length === 1 && changedSince(code, message)) refused(w.es[0], message!);
      else {
        notify(approveFailure(err, w.es.length === 1 ? iso(w.es[0].name) : `${count(w.es.length)} uploads`).replace('wasn’t approved', `wasn’t ${verdictDone(w.action)}`), true);
        d.reload();
      }
    }
  }

  /** Nothing was saved: the upload is in the list again as it was, until it is read again. */
  function refused(e: Card, why: string) {
    notify(`${iso(e.name)}: ${why}`, true, { action: { label: 'Reload it', run: () => d.reread(e.id) } });
  }

  function undo(key: string) {
    const w = waiting.get(key);
    if (!w) return;
    clearTimeout(w.timer);
    waiting.delete(key);
    // Back in the queue at the end (ADR 0024): here at once and, for the main queue, on the server.
    const back = w.es.map((e) => e.id);
    const q = d.data();
    if (q) d.set(toEnd(q as Q & { items: { id: string }[] }, back));
    if (partsOf(w.action).main) gql(REQUEUE_EMOTES, { ids: back }).then(() => d.changed?.(), () => {});
    d.restored(back);
    said = { id: ++lastSeq, text: `${w.es.length === 1 ? iso(w.es[0].name) + ' is' : count(w.es.length) + ' uploads are'} back at the end of the queue`, tone: 'back', at: performance.now() };
  }
  const undoLatest = () => waiting.size && undo([...waiting.keys()].pop()!);
  const flush = (leavingPage = false) => [...waiting.keys()].forEach((k) => void send(k, leavingPage));
  onDestroy(() => flush());

  return { waiting, decide, undo, undoLatest, flush, get last() { return last; }, get next() { return next; } };
}
