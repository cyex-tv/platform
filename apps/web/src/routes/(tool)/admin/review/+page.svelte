<script lang="ts">
  // The emote review queue. Three tabs: Pending (uploads waiting for their public-listing verdict,
  // private ones included, ADR 0042), Personal use (approved uploads whose personal use waits) and
  // Resolved (what was decided, by whom, when and why). Subscribers' uploads come first.
  //
  // Three ways to work the queue, remembered per staff member on this device (review/view.ts):
  //   Focus  one upload at a time, big, details beside it, a sticky action bar
  //   List   dense rows with inline verdicts, selectable for bulk
  //   Grid   cards with quick verdicts, selectable for bulk
  // Resolved always shows its decision list.
  //
  // Verdicts (review/actions.ts): Approve (the public listing alone) is the primary, Reject the
  // other; "Approve both" (listing and personal use) is quieter, and says so when personal use
  // will be denied for a wide emote. The rarer single decisions are in the inspector's More menu.
  // A rejection or a denial asks for a reason, which is optional. Every verdict leaves the view at
  // once and is sent after UNDO_MS: the toast's Undo (or U) takes it back before anything is sent.
  // Leaving the page sends what is waiting.
  //
  // The picked upload opens in the inspector: beside the list on very wide windows, otherwise in
  // a drawer (a bottom sheet on phones). Keys: J/K (and the arrows) move, Enter opens, A approves,
  // B approves both, R rejects, P/D/N the single decisions, X selects, U undoes, Esc clears.
  import { goto } from '$app/navigation';
  import { page } from '$app/state';
  import { fetchWith, gql } from '$lib/api';
  import UserFilter from '$lib/components/UserFilter.svelte';
  import type { Person } from '$lib/components/user-filter';
  import { ready } from '$lib/emote';
  import { onDestroy, tick, untrack } from 'svelte';
  import { SvelteMap } from 'svelte/reactivity';
  import { count, iso } from '$lib/format';
  import type { EmoteFieldsFragment, ReviewQueueFacetsQuery, ReviewQueueOrder, ReviewSort, ReviewTab } from '$lib/gql/graphql';
  import { APPROVE, REJECT, REQUEUE_EMOTES, REVIEW_APPROVALS, REVIEW_EMOTES, REVIEW_QUEUE, REVIEW_QUEUE_FACETS, REVIEW_TOP_UPLOADERS, REVIEW_REASONS } from '$lib/queries';
  import IconButton from '$lib/components/IconButton.svelte';
  import Segmented from '$lib/components/Segmented.svelte';
  import State from '$lib/components/State.svelte';
  import Icon from '$lib/components/Icon.svelte';
  import ReviewInspector from '$lib/admin/ReviewInspector.svelte';
  import Bar from '$lib/admin/ui/Bar.svelte';
  import BulkBar from '$lib/admin/BulkBar.svelte';
  import { fitSticky } from '$lib/admin/shell/fit';
  import { batchSummary } from '$lib/admin/bulk';
  import { all as pickAll, EMPTY, range as pickRange, toggle as pickToggle, type Selection, type Step } from '$lib/components/browse/selection';
  import { approveFailure, blockedReason, decisionOf, partsOf, settle, step, toEnd, tooWideForPersonal, withheld, after, approvalsInput, type Action, type Approvals, type Decision, type Mode, type Reviewer } from '$lib/admin/queue';
  import { actionOfKey, allOf, asksReason, reasonArg, reasonOrNone, verdictDone, verdictLabel, verdictsFor } from '$lib/admin/review/actions';
  import { facetOptions, originFilter } from '$lib/admin/review/origin';
  import { loadView, saveView, type View } from '$lib/admin/review/view';
  import FocusView from '$lib/admin/review/FocusView.svelte';
  import QueueGrid from '$lib/admin/review/QueueGrid.svelte';
  import QueueList from '$lib/admin/review/QueueList.svelte';
  import ResolvedList from '$lib/admin/review/ResolvedList.svelte';
  import Drawer from '$lib/admin/review/Drawer.svelte';
  import ReasonPicker from '$lib/admin/review/ReasonPicker.svelte';
  import LoadGate from '$lib/tool/LoadGate.svelte';
  import { REVIEW_DETAIL_KEYS, REVIEW_KEYS } from '$lib/admin/review-keys';
  import { registerShortcuts } from '$lib/shell/shortcuts.svelte';
  import { loader } from '$lib/tool/loader.svelte';
  import { dismiss, fail, notify } from '$lib/tool/notices.svelte';
  import { can, session } from '$lib/tool/session.svelte';
  import { media, SMALL } from '$lib/media.svelte';
  import { BP, from } from '$lib/breakpoints';
  import { quiet } from '$lib/quiet';

  const PER_PAGE = 50;
  // The ready reasons staff keep (reviewReasons); none until they load, and none if that fails.
  let reasons = $state<string[]>([]);
  $effect(() => {
    void quiet(gql(REVIEW_REASONS, {}).then((r) => (reasons = r.reviewReasons)), 'review reasons');
  });
  const editReasons = can('review.settings');
  const reviewer = $derived<Reviewer>({ listing: can('emotes.review'), personal: can('emotes.review_personal') });
  type Tab = 'pending' | 'personal' | 'resolved';
  type Sort = 'uploaded' | 'reviewed' | 'uploader' | 'name';

  // The address holds what is shown: tab, search, uploader, origin (region, country, script), sort, order, page.
  const p = $derived(page.url.searchParams);
  const tab = $derived<Tab>(!reviewer.listing || p.get('tab') === 'personal' ? 'personal' : p.get('tab') === 'resolved' ? 'resolved' : 'pending');
  const mode = $derived<Mode>(tab === 'personal' ? 'personal' : 'main');
  const verdicts = $derived(verdictsFor(mode, reviewer));
  const resolved = $derived(tab === 'resolved');
  const sort = $derived.by<Sort>(() => {
    const s = p.get('sort');
    if (s === 'uploader' || s === 'name' || (s === 'reviewed' && resolved) || s === 'uploaded') return s;
    return resolved ? 'reviewed' : 'uploaded';
  });
  const byText = $derived(sort === 'name' || sort === 'uploader');
  const desc = $derived(p.has('order') ? p.get('order') === 'desc' : !byText);
  const pageNo = $derived(Math.max(1, Number(p.get('page')) || 1));
  let search = $state(page.url.searchParams.get('q') ?? '');

  // How this staff member works the queue: remembered per account on this device.
  let chosen = $state<View>('grid');
  const me = $derived(session.me?.id ?? null);
  $effect(() => {
    chosen = loadView(me);
  });
  function setView(v: View) {
    chosen = v;
    saveView(me, v);
    drawerOpen = false;
    tick().then(() => cur && focusCard(cur));
  }
  // Resolved shows its decision list whatever the choice.
  const view = $derived<View | 'resolved'>(resolved ? 'resolved' : chosen);

  function go(next: Record<string, string | null>, replace = false) {
    const q = new URLSearchParams(page.url.searchParams);
    for (const [k, v] of Object.entries(next)) if (v) q.set(k, v); else q.delete(k);
    if (!('page' in next)) q.delete('page');
    const s = q.toString();
    return goto(s ? `?${s}` : '?', { keepFocus: true, noScroll: replace, replaceState: replace });
  }
  let typing: ReturnType<typeof setTimeout> | undefined;
  function onsearch() {
    clearTimeout(typing);
    typing = setTimeout(() => go({ q: search.trim() || null }, true), 250);
  }

  // Where uploads came from and their names' script (ADR 0046): in every tab, Resolved included.
  const origin = $derived(originFilter(p));
  const L = loader(async ({ fetch }) => {
    const filter = {
      tab: tab.toUpperCase() as ReviewTab,
      search: p.get('q') || null,
      uploaderId: p.get('uploader') || null,
      sort: sort.toUpperCase() as ReviewSort,
      descending: byText ? desc : null,
      ...origin,
    };
    const order: ReviewQueueOrder = desc ? 'NEWEST' : 'OLDEST';
    return (await gql(REVIEW_QUEUE, { page: pageNo, perPage: PER_PAGE, filter, order }, fetch)).reviewQueue;
  });
  // How the same read splits by region, country and script, for the three selects (each list
  // ignores its own filter). Asked again when the filters change and after each queue load, so
  // the counts follow verdicts; a failure only leaves the selects without counts.
  let facets = $state<ReviewQueueFacetsQuery['reviewQueueFacets'] | null>(null);
  $effect(() => {
    void L.data;
    const filter = { tab: tab.toUpperCase() as ReviewTab, search: p.get('q') || null, uploaderId: p.get('uploader') || null, ...origin };
    const ctl = new AbortController();
    untrack(() =>
      gql(REVIEW_QUEUE_FACETS, { filter }, fetchWith(ctl.signal))
        .then((r) => !ctl.signal.aborted && (facets = r.reviewQueueFacets))
        .catch(() => {}),
    );
    return () => ctl.abort();
  });
  const regionOptions = $derived(facetOptions('region', facets?.regions, origin.region, count));
  const countryOptions = $derived(facetOptions('country', facets?.countries, origin.country, count));
  const scriptOptions = $derived(facetOptions('script', facets?.scripts, origin.script, count));
  const uploader = $derived(p.get('uploader') ?? '');
  const topUploaders = async (signal: AbortSignal): Promise<Person[]> =>
    (await gql(REVIEW_TOP_UPLOADERS, { filter: { tab: tab.toUpperCase() as ReviewTab, search: p.get('q') || null }, limit: 5 }, fetchWith(signal))).reviewTopUploaders;
  // Filters set beyond the tab and the search: the count on the narrow Filters button.
  const filtersSet = $derived((uploader ? 1 : 0) + (p.has('sort') ? 1 : 0) + (p.has('order') ? 1 : 0) + (origin.region ? 1 : 0) + (origin.country ? 1 : 0) + (origin.script ? 1 : 0));
  const originSet = $derived(!!(origin.region || origin.country || origin.script));
  let filtersOpen = $state(false);

  // Verdicts waiting out their undo time, and the uploads in them.
  type Card = EmoteFieldsFragment & { approvals?: Approvals | null };
  type Waiting = { es: Card[]; action: Action; reason?: string; uuid: string; timer: ReturnType<typeof setTimeout>; toast: number };
  const waiting = new SvelteMap<string, Waiting>();
  const held = $derived(
    [...waiting.values()].flatMap((w) => {
      const x = partsOf(w.action);
      return w.es.map((e) => ({ id: e.id, private: e.flags.private, main: x.main, personal: x.personal && e.approvals?.personalUse === 'PENDING' }));
    }),
  );
  const shown = $derived(withheld(L.data, held, tab.toUpperCase()));
  const items = $derived(shown.items as Card[]);
  const total = $derived(shown.total);
  const pages = $derived(Math.max(1, Math.ceil(total / PER_PAGE)));
  const counts = $derived(L.data ? shown.counts : undefined);
  const left = $derived(counts ? (reviewer.listing ? counts.pending : counts.personal) : null);
  const subscribers = $derived(new Set(L.data?.subscriberIds ?? []));

  $effect(() => {
    const a = registerShortcuts(REVIEW_KEYS);
    const b = registerShortcuts(REVIEW_DETAIL_KEYS);
    return () => (a(), b());
  });

  let reasonPicker: ReturnType<typeof ReasonPicker>;
  let listEl = $state<HTMLUListElement>();

  // Picked uploads (on this page only) for a verdict on many.
  let sel = $state<Selection>(EMPTY);
  let selNote = $state('');
  let noteTimer: ReturnType<typeof setTimeout> | undefined;
  const picked = $derived(new Set(sel.ids));
  function pick(s: Step) {
    sel = s.sel;
    if (s.refused) {
      clearTimeout(noteTimer);
      selNote = 'You can select up to 100 at a time.';
      noteTimer = setTimeout(() => (selNote = ''), 3000);
    }
  }
  const ids = () => items.map((e) => e.id);
  function pickOne(id: string, shift: boolean) {
    pick(shift ? pickRange(sel, ids(), id) : pickToggle(sel, id));
  }
  $effect(() => {
    if (!L.data) return;
    const visible = new Set(items.map((e) => e.id));
    untrack(() => {
      if (resolved && sel.ids.length) sel = EMPTY;
      else if (sel.ids.some((id) => !visible.has(id))) sel = { ids: sel.ids.filter((id) => visible.has(id)), anchor: sel.anchor && visible.has(sel.anchor) ? sel.anchor : null };
    });
  });

  // The current upload: the list's one tab stop, the one the inspector and the focus view show.
  let cur = $state<string | null>(null);
  let openAfterLoad: 'first' | 'last' | null = null;
  const at = $derived(Math.max(0, items.findIndex((e) => e.id === cur)));
  const current = $derived(items.find((e) => e.id === cur) ?? null);
  const place = $derived((pageNo - 1) * PER_PAGE + at + 1);
  const hasPrev = $derived(at > 0 || pageNo > 1);
  const hasNext = $derived(at < items.length - 1 || pageNo < pages);
  $effect(() => {
    if (!L.data) return;
    const list = items;
    untrack(() => {
      if (openAfterLoad && list.length) {
        cur = (openAfterLoad === 'first' ? list[0] : list[list.length - 1]).id;
        openAfterLoad = null;
      } else if (!list.some((e) => e.id === cur)) cur = list[0]?.id ?? null;
    });
  });

  // Where the inspector goes: beside the list on very wide windows, else in the drawer.
  const wideQuery = media(from(BP.wide));
  const aside = $derived(wideQuery.matches && view !== 'focus');
  let drawerOpen = $state(false);
  $effect(() => {
    if (aside || view === 'focus') untrack(() => (drawerOpen = false));
  });
  const inspected = $derived(view === 'focus' ? null : aside || drawerOpen ? current : null);

  const card = (id: string) => listEl?.querySelector<HTMLElement>(`[data-card="${CSS.escape(id)}"]`);
  function focusCard(id: string) {
    cur = id;
    if (drawerOpen || view === 'focus') return;
    const el = card(id);
    el?.focus();
    el?.scrollIntoView({ block: 'nearest', behavior: 'instant' });
  }
  const columns = () => (view === 'grid' && listEl ? getComputedStyle(listEl).gridTemplateColumns.split(' ').filter(Boolean).length : 1);

  function openDetail(id: string) {
    cur = id;
    if (view === 'focus') return;
    if (aside) focusCard(id);
    else drawerOpen = true;
  }

  /** Previous or next upload, across pages. */
  function move(delta: 1 | -1) {
    const i = at + delta;
    if (i >= 0 && i < items.length) focusCard(items[i].id);
    else if (delta === 1 && pageNo < pages) {
      openAfterLoad = 'first';
      go({ page: String(pageNo + 1) });
    } else if (delta === -1 && pageNo > 1) {
      openAfterLoad = 'last';
      go({ page: pageNo > 2 ? String(pageNo - 1) : null });
    }
  }

  const TYPING = 'input, textarea, select, [contenteditable], [role="radiogroup"], [role="menu"], [role="menuitem"]';
  function onkeydown(ev: KeyboardEvent) {
    if (ev.defaultPrevented || !items.length) return;
    const openDialog = document.querySelector('dialog[open]');
    if (openDialog && !openDialog.hasAttribute('data-drawer')) return;
    const t = ev.target as HTMLElement | null;
    if ((ev.ctrlKey || ev.metaKey) && !ev.altKey && ev.key.toLowerCase() === 'a' && !resolved && !t?.closest(TYPING)) {
      ev.preventDefault();
      pick(pickAll(sel, ids()));
      return;
    }
    if (ev.ctrlKey || ev.metaKey || ev.altKey) return;
    if (ev.key === 'Escape' && sel.ids.length && !openDialog && !t?.closest('input, textarea, select')) {
      ev.preventDefault();
      sel = EMPTY;
      return;
    }
    if (t?.closest(TYPING)) return;
    const k = ev.key.toLowerCase();
    const onButton = !!t?.closest('a, button');
    const inPanel = !!openDialog || !!t?.closest('[data-inspector]');

    // Moving: J/K everywhere; the arrows by view (grid in two directions, list up and down, focus
    // and the inspector left and right).
    let delta: 1 | -1 | null = k === 'j' ? 1 : k === 'k' ? -1 : null;
    if (delta === null && (view === 'focus' || inPanel)) delta = ev.key === 'ArrowRight' ? 1 : ev.key === 'ArrowLeft' ? -1 : null;
    if (delta === null && view !== 'focus' && !inPanel) {
      if (view === 'grid') {
        const next = step(ev.key, at, items.length, columns());
        if (next !== null && !(onButton && (ev.key === 'Home' || ev.key === 'End'))) {
          ev.preventDefault();
          focusCard(items[next].id);
          return;
        }
      } else if (ev.key === 'ArrowDown' || ev.key === 'ArrowUp') delta = ev.key === 'ArrowDown' ? 1 : -1;
    }
    if (delta !== null) {
      ev.preventDefault();
      move(delta);
      return;
    }
    if (onButton && (ev.key === 'Enter' || ev.key === ' ')) return;
    const e = current;
    if (!e) return;
    if ((ev.key === 'Enter' || ev.key === ' ') && view !== 'focus' && !inPanel) {
      ev.preventDefault();
      openDetail(e.id);
    } else if (k === 'x' && !resolved && view !== 'focus' && !ev.repeat) {
      ev.preventDefault();
      pickOne(e.id, ev.shiftKey);
    } else if (k === 'u' && !ev.repeat && waiting.size) {
      ev.preventDefault();
      undo([...waiting.keys()].pop()!);
    } else if (!resolved && !ev.repeat && !ev.shiftKey) {
      const a = actionOfKey(ev.key, mode, reviewer);
      if (a) {
        ev.preventDefault();
        act(e, a);
      }
    }
  }

  const UNDO_MS = 5000;
  let batchSeq = 0;

  /** Uploads leaving the view: the current one moves on to what follows. */
  function advance(gone: string[]) {
    const out = new Set(gone);
    const first = items.findIndex((e) => out.has(e.id));
    const rest = items.filter((e) => !out.has(e.id));
    const nextId = first < 0 ? cur : (rest[after(first, rest.length + 1) ?? -1]?.id ?? null);
    const more = total - gone.length > 0;
    if (nextId) {
      cur = nextId;
      if (!drawerOpen && view !== 'focus') tick().then(() => focusCard(nextId));
    } else if (more) {
      openAfterLoad = 'first';
      L.reload();
    } else {
      drawerOpen = false;
      cur = null;
      tick().then(() => document.querySelector<HTMLElement>('h1')?.focus());
    }
  }
  /** Whether a verdict takes the upload out of the tab shown. */
  const leaves = (a: Action) => (mode === 'personal' ? partsOf(a).personal : partsOf(a).main);
  /** What the cards show after a verdict, before the next load (Approve both on a wide emote: personal use denied). */
  function localDecision(a: Action, e: Card): Decision | null {
    const d = decisionOf(a);
    if (d && a === 'both' && tooWideForPersonal(e)) return { listing: 'APPROVE', personal: 'DENY' };
    return d;
  }
  /** The loaded queue after a verdict was sent: what leaves this tab is gone, counts drop, the rest shows its new approvals. */
  function shrink<Q extends NonNullable<typeof L.data>>(q: Q, es: Card[], a: Action): Q {
    const out = new Set(es.map((e) => e.id));
    const x = partsOf(a);
    const main = x.main ? es : [];
    const pub = main.filter((e) => !e.flags.private).length;
    const pers = x.personal ? es.filter((e) => e.approvals?.personalUse === 'PENDING').length : 0;
    const c = resolved ? q.counts : { pending: Math.max(0, q.counts.pending - main.length), public: Math.max(0, q.counts.public - pub), limited: Math.max(0, q.counts.limited - (main.length - pub)), personal: Math.max(0, q.counts.personal - pers) };
    if (!leaves(a)) return { ...q, counts: c, items: q.items.map((e) => (out.has(e.id) ? { ...e, approvals: settle(e.approvals, localDecision(a, e as Card)) } : e)) };
    const inTab = mode === 'personal' ? es.length : main.length;
    return { ...q, items: q.items.filter((e) => !out.has(e.id)), total: Math.max(0, q.total - inTab), counts: c };
  }

  /** A verdict on one upload or the picked ones: they leave at once, one Undo for all, sent after UNDO_MS. */
  function decide(es: Card[], action: Action, reason?: string) {
    if (!es.length || es.some((e) => waiting.has(e.id))) return;
    const key = es.length === 1 ? es[0].id : `batch-${++batchSeq}`;
    if (es.length > 1) sel = EMPTY;
    if (leaves(action)) advance(es.map((e) => e.id));
    const n = es.length;
    const what = n === 1 ? iso(es[0].name) : `${count(n)} uploads`;
    const toast = notify(`${what} ${verdictDone(action)}.`, false, { ms: UNDO_MS, action: { label: 'Undo', run: () => undo(key) } });
    waiting.set(key, { es, action, reason, uuid: crypto.randomUUID(), toast, timer: setTimeout(() => void send(key), UNDO_MS) });
  }

  const keepalive: typeof fetch = (input, init) => fetch(input, { ...init, keepalive: true });
  type Outcome = { done: readonly string[]; failed: readonly { id: string; code: string; message: string }[] };
  /** One call for a verdict: Approve by approveEmote (one) or reviewEmotes (many), Reject by rejectEmote or reviewEmotes, the rest by reviewApprovals. */
  async function call(w: Waiting, how: typeof fetch): Promise<Outcome> {
    const idList = w.es.map((e) => e.id);
    if (w.action === 'listing' && idList.length === 1) {
      await gql(APPROVE, { id: idList[0] }, how);
      return { done: idList, failed: [] };
    }
    if (w.action === 'listing') return (await gql(REVIEW_EMOTES, { ids: idList, verdict: 'APPROVE' }, how)).reviewEmotes;
    if (w.action === 'reject' && idList.length === 1) {
      await gql(REJECT, { id: idList[0], reason: reasonArg(w.reason) }, how);
      return { done: idList, failed: [] };
    }
    if (w.action === 'reject') return (await gql(REVIEW_EMOTES, { ids: idList, verdict: 'REJECT', reason: reasonArg(w.reason) }, how)).reviewEmotes;
    return (await gql(REVIEW_APPROVALS, { ids: idList, input: approvalsInput(decisionOf(w.action)!, w.reason), idempotencyKey: w.uuid }, how)).reviewApprovals;
  }
  async function send(key: string, leaving = false) {
    const w = waiting.get(key);
    if (!w) return;
    clearTimeout(w.timer);
    try {
      const out = await call(w, leaving ? keepalive : fetch);
      waiting.delete(key);
      if (out.failed.length && !leaving) {
        notify(w.es.length === 1 ? `${iso(w.es[0].name)}: ${out.failed[0].message || 'not saved.'}` : batchSummary(out, verdictDone(w.action)), true);
        L.reload();
        return;
      }
      const q = L.data;
      if (q) L.set(shrink(q, w.es.filter((e) => out.done.includes(e.id)), w.action));
    } catch (err) {
      waiting.delete(key);
      if (leaving) return;
      if ((err as { code?: unknown } | null)?.code === 'signed_out') fail(err);
      else {
        notify(approveFailure(err, w.es.length === 1 ? iso(w.es[0].name) : `${count(w.es.length)} uploads`).replace('wasn’t approved', `wasn’t ${verdictDone(w.action)}`), true);
        L.reload();
      }
    }
  }
  function undo(key: string) {
    const w = waiting.get(key);
    if (!w) return;
    clearTimeout(w.timer);
    waiting.delete(key);
    dismiss(w.toast);
    // Back in the queue at the end (ADR 0024): here at once and, for the main queue, on the server.
    const back = w.es.map((e) => e.id);
    if (L.data) L.set(toEnd(L.data, back));
    if (partsOf(w.action).main) gql(REQUEUE_EMOTES, { ids: back }).catch(() => {});
    if (view === 'focus' || drawerOpen) cur = back[0];
    notify(`${w.es.length === 1 ? iso(w.es[0].name) + ' is' : count(w.es.length) + ' uploads are'} back at the end of the queue.`, false);
  }
  const undoLatest = () => waiting.size && undo([...waiting.keys()].pop()!);
  const flush = (leavingPage = false) => [...waiting.keys()].forEach((k) => void send(k, leavingPage));
  onDestroy(() => flush());
  function onbeforeunload(ev: BeforeUnloadEvent) {
    if (!waiting.size) return;
    ev.preventDefault();
    ev.returnValue = '';
  }

  // A rejection or denial: the reason dialog first (the reason may be left out).
  let asking = $state<{ es: Card[]; action: Action } | null>(null);
  function ask(es: Card[], action: Action) {
    asking = { es, action };
    reasonPicker.open();
  }
  function submitReason(reason: string) {
    const a = asking;
    if (!a) return;
    asking = null;
    decide(a.es, a.action, reasonOrNone(reason));
  }
  const reasonTitle = $derived.by(() => {
    if (!asking) return 'Reason';
    const n = asking.es.length;
    const what = n === 1 ? iso(asking.es[0].name) : `${count(n)} uploads`;
    return asking.action === 'reject' ? `Reject ${what}` : asking.action === 'deny-listing' ? `Deny public listing for ${what}` : `Deny personal use for ${what}`;
  });

  /** A button or key on one upload. */
  function act(e: Card, a: Action) {
    const why = blockedReason(a, e);
    if (why) return void notify(why, true);
    if (!asksReason(a) && !ready(e)) return void notify(`${iso(e.name)} is still processing.`, true);
    if (asksReason(a)) ask([e], a);
    else decide([e], a);
  }
  /** The same verdict on every picked upload. */
  function actMany(a: Action) {
    const list = items.filter((e) => picked.has(e.id) && (asksReason(a) || ready(e)) && !blockedReason(a, e) && !waiting.has(e.id));
    if (!list.length) return void notify('None of the selected uploads can take that.', true);
    if (asksReason(a)) ask(list, a);
    else decide(list, a);
  }

  /** A resolved upload's approvals changed in the inspector. */
  function changed(id: string, a: Approvals) {
    const q = L.data;
    if (q) L.set({ ...q, items: q.items.map((e) => (e.id === id ? { ...e, approvals: { ...e.approvals, ...a } } : e)) });
  }
  async function requeue(e: Card) {
    try {
      const out = (await gql(REQUEUE_EMOTES, { ids: [e.id] })).requeueEmotes;
      if (out.failed.length) return void notify(out.failed[0].message || 'Couldn’t put it back in the queue.', true);
      notify(`${iso(e.name)} is back at the end of the queue.`, false);
      L.reload();
    } catch (err) {
      fail(err);
    }
  }

  const narrow = $derived(media(SMALL).matches);
  const TABS = $derived([
    ...(reviewer.listing ? [{ value: 'pending' as Tab, label: counts ? `Pending ${count(counts.pending)}` : 'Pending', icon: 'inbox' as const }] : []),
    { value: 'personal' as Tab, label: `${narrow ? 'Personal' : 'Personal use'}${counts ? ` ${count(counts.personal)}` : ''}`, icon: 'user' as const },
    ...(reviewer.listing ? [{ value: 'resolved' as Tab, label: 'Resolved', icon: 'check' as const }] : []),
  ]);
  const VIEW_OPTIONS = [
    { value: 'focus' as View, label: 'One at a time', icon: 'image' as const },
    { value: 'list' as View, label: 'List', icon: 'list' as const },
    { value: 'grid' as View, label: 'Grid', icon: 'grid' as const },
  ];
  const bulkActions = $derived(allOf(verdicts).filter((a) => a === verdicts.primary || a === verdicts.quiet || a === verdicts.negative));
</script>

<svelte:head><title>Review - Admin - cyex.tv</title></svelte:head>

<svelte:window {onkeydown} {onbeforeunload} onpagehide={() => flush(true)} />

{#snippet inspector(inDrawer: boolean)}
  {#if current}
    <ReviewInspector
      emote={current}
      {place}
      {total}
      busy={waiting.has(current.id)}
      {resolved}
      {hasPrev}
      {hasNext}
      onprev={() => move(-1)}
      onnext={() => move(1)}
      {mode}
      {reviewer}
      onact={(a) => current && act(current, a)}
      onapprovals={changed}
      {inDrawer}
      onclose={inDrawer ? () => (drawerOpen = false) : undefined}
    />
  {/if}
{/snippet}

<div class="work" class:aside>
  <div class="col">
    <Bar title="Review queue" count={left !== null ? `${count(left)} left` : null}>
      {#snippet actions()}
        {#if !resolved}<div class="views"><Segmented label="View" size="s" iconOnly options={VIEW_OPTIONS} value={chosen} onchange={setView} /></div>{/if}
        {#if editReasons}<a class="ui-btn secondary small reasons" href="/admin/review/reasons" aria-label="Rejection reasons" title="Rejection reasons"><Icon name="settings" size={15} /><span>Rejection reasons</span></a>{/if}
      {/snippet}
      {#snippet tools()}
        <div class="tb"><div class="tbi">
          <div class="tabs"><Segmented label="Queue" size="s" options={TABS} value={tab} onchange={(v) => go({ tab: v === 'pending' ? null : v, sort: null, order: null })} /></div>
          <div class="find-row ui-compact">
            <label class="adm-find find">
              <Icon name="search" size={15} />
              <span class="sr-only">Search by emote or uploader</span>
              <input class="ui-input" type="search" bind:value={search} oninput={onsearch} placeholder="Emote or uploader…" autocomplete="off" spellcheck="false" maxlength="100" />
            </label>
            <button class="ui-btn secondary small ftoggle" type="button" aria-expanded={filtersOpen} aria-controls="review-filters" onclick={() => (filtersOpen = !filtersOpen)}>
              <Icon name="sliders" size={15} /><span>Filters</span>{#if filtersSet}<span class="fc adm-num">{filtersSet}</span>{/if}
            </button>
          </div>
          <div class="filters" id="review-filters" class:open={filtersOpen}>
            <UserFilter label="Uploader" hideLabel placeholder="Any uploader" width="180px" value={uploader} onchange={(id) => go({ uploader: id || null })}
              top={topUploaders} topKey="{tab}|{p.get('q') ?? ''}" topLabel="Most uploads here" />
            <select class="ui-input pick" aria-label="Sort" value={sort} onchange={(e) => go({ sort: e.currentTarget.value })}>
              <option value="uploaded">Upload date</option>
              {#if resolved}<option value="reviewed">Review date</option>{/if}
              <option value="uploader">Uploader</option>
              <option value="name">Name</option>
            </select>
            <select class="ui-input pick" aria-label="Order" value={desc ? 'desc' : 'asc'} onchange={(e) => go({ order: e.currentTarget.value })}>
              {#if byText}
                <option value="asc">A to Z</option>
                <option value="desc">Z to A</option>
              {:else}
                <option value="desc">Newest first</option>
                <option value="asc">Oldest first</option>
              {/if}
            </select>
            <select class="ui-input pick og" aria-label="Region" value={origin.region ?? ''} onchange={(e) => go({ region: e.currentTarget.value || null })}>
              <option value="">Any region</option>
              {#each regionOptions as o (o.value)}<option value={o.value}>{o.label}</option>{/each}
            </select>
            <select class="ui-input pick og" aria-label="Country" value={origin.country ?? ''} onchange={(e) => go({ country: e.currentTarget.value || null })}>
              <option value="">Any country</option>
              {#each countryOptions as o (o.value)}<option value={o.value}>{o.label}</option>{/each}
            </select>
            <select class="ui-input pick og" aria-label="Name script" value={origin.script ?? ''} onchange={(e) => go({ script: e.currentTarget.value || null })}>
              <option value="">Any script</option>
              {#each scriptOptions as o (o.value)}<option value={o.value}>{o.label}</option>{/each}
            </select>
            <IconButton label="Refresh" icon="refresh" variant="outline" tip="bottom-end" disabled={L.loading} onclick={() => L.reload()} />
          </div>
        </div></div>
      {/snippet}
    </Bar>
    <p class="sr-only" id="queue-keys">J and K or the arrow keys move between uploads. Enter opens one. A approves the public listing, B approves listing and personal use, R rejects, P approves personal use only, D denies the listing, N denies personal use. X selects uploads for bulk actions. U undoes the last verdict while its toast is visible.</p>

    <LoadGate source={L} label="Loading queue…">
      {#snippet children()}
        {#if items.length === 0}
          {#if p.get('q') || uploader || originSet}
            <State title="Nothing matches.">No uploads in this tab match that search or those filters.</State>
          {:else if resolved}
            <State title="No resolved uploads yet.">Approved and rejected uploads appear here.</State>
          {:else if tab === 'personal'}
            <State title="Nothing waiting for personal use.">Approved uploads appear here until reviewed for personal use.</State>
          {:else}
            <State title="Nothing waiting.">New uploads appear here.</State>
          {/if}
        {:else if view === 'focus' && current}
          <FocusView emote={current} {place} {total} {hasPrev} {hasNext} onprev={() => move(-1)} onnext={() => move(1)} busy={waiting.has(current.id)} {mode} {reviewer}
            onact={(a) => current && act(current, a)} undoable={waiting.size} onundo={undoLatest} />
        {:else if view === 'resolved'}
          <ResolvedList {items} {cur} inspected={inspected?.id ?? null} loading={L.loading} bind:el={listEl} onfocus={(id) => (cur = id)} onopen={openDetail} onrequeue={requeue} />
        {:else if view === 'list'}
          <QueueList {items} {cur} inspected={inspected?.id ?? null} {picked} {subscribers} busy={null} {mode} {reviewer} loading={L.loading} bind:el={listEl}
            onfocus={(id) => (cur = id)} onopen={openDetail} onpick={pickOne} onact={act} />
        {:else}
          <QueueGrid {items} {cur} inspected={inspected?.id ?? null} {picked} {subscribers} busy={null} {mode} {reviewer} loading={L.loading} bind:el={listEl}
            onfocus={(id) => (cur = id)} onopen={openDetail} onpick={pickOne} onact={act} />
        {/if}
        {#if items.length && view !== 'focus'}
          {#if pages > 1}
            <nav class="adm-pager" aria-label="Queue pages">
              <button class="ui-btn secondary small" type="button" disabled={pageNo <= 1 || L.loading} onclick={() => go({ page: pageNo > 2 ? String(pageNo - 1) : null })}>Previous</button>
              <span class="ui-hint ui-num">{count((pageNo - 1) * PER_PAGE + 1)}-{count(Math.min(total, pageNo * PER_PAGE))} of {count(total)}</span>
              <button class="ui-btn secondary small" type="button" disabled={pageNo >= pages || L.loading} onclick={() => go({ page: String(pageNo + 1) })}>Next</button>
            </nav>
          {:else}
            <p class="adm-pager total">{count(total)} {total === 1 ? 'upload' : 'uploads'}</p>
          {/if}
        {/if}
      {/snippet}
    </LoadGate>

    {#if sel.ids.length && !resolved && view !== 'focus' && bulkActions.length}
      <BulkBar n={sel.ids.length} status={selNote} onclear={() => (sel = EMPTY)} onall={sel.ids.length < Math.min(items.length, 100) ? () => pick(pickAll(sel, ids())) : undefined}>
        {#if verdicts.negative}<button class="ui-btn danger small" type="button" onclick={() => actMany(verdicts.negative!)}><Icon name="x" size={15} />{verdictLabel(verdicts.negative, mode)}</button>{/if}
        {#if verdicts.quiet}<button class="ui-btn secondary small" type="button" onclick={() => actMany(verdicts.quiet!)}>{verdictLabel(verdicts.quiet, mode)}</button>{/if}
        {#if verdicts.primary}<button class="ui-btn primary small" type="button" onclick={() => actMany(verdicts.primary!)}><Icon name="check" size={15} />{verdictLabel(verdicts.primary, mode)} {count(sel.ids.length)}</button>{/if}
      </BulkBar>
    {/if}
  </div>

  {#if aside}
    <aside class="panel" aria-label="Upload" use:fitSticky>
      {#if current}
        {@render inspector(false)}
      {:else}
        <div class="adm-ip-head"><span class="adm-label">Upload</span></div>
        <p class="none">Select an upload to see it at every size, its uploader and its history.</p>
      {/if}
    </aside>
  {/if}
</div>

<Drawer bind:open={drawerOpen} label="Upload">{@render inspector(true)}</Drawer>

<ReasonPicker bind:this={reasonPicker} title={reasonTitle} action={asking?.action === 'reject' ? 'Reject' : 'Deny'} presets={reasons}
  hint={asking && asking.es.length > 1 ? 'Optional. Shown to each uploader.' : 'Optional. Shown to the uploader.'} onsubmit={submitReason} />

<style>
  /* The queue, and on very wide windows the inspector beside it (the admin Split's shape). */
  .work { display: grid; grid-template-columns: minmax(0, 1fr); align-items: start; min-width: 0; }
  .col { min-width: 0; }
  @media (min-width: 1600px) {
    .work.aside { grid-template-columns: minmax(0, 1fr) clamp(440px, 32%, 600px); column-gap: var(--aside-gap); margin: calc(-1 * var(--rail-gap)) 0 -48px; }
    .work.aside .col { padding: var(--rail-gap) 0 48px; }
    .panel { position: sticky; top: var(--top-h); align-self: start; min-height: calc(100svh - var(--top-h)); min-width: 0;
      margin-right: calc(-1 * var(--page-pad)); border-left: 1px solid var(--border); background: var(--surface); }
    .panel:global([data-tall]) { position: relative; top: auto; }
  }
  .none { margin: 0; padding: 16px; font-size: var(--t-small); color: var(--dim); }
  .total { margin-top: 16px; }

  /* Head actions: the view switch and the reasons link; the link drops its words on phones. */
  .views { min-width: 0; }
  @media (max-width: 639.98px) {
    .reasons span { display: none; }
    .reasons { width: var(--ctl-s, 32px); padding: 0; justify-content: center; }
  }

  /* The toolbar: tabs, search and filters in one row where they fit; narrower, the filters fold
     behind a Filters button under the search. Never wider than the column. */
  .tb { flex: 1 1 100%; min-width: 0; container-type: inline-size; }
  .tbi { display: grid; grid-template-columns: auto minmax(200px, 1fr) auto; align-items: center; gap: 8px; min-width: 0; }
  .tabs { min-width: 0; max-width: 100%; overflow-x: auto; scrollbar-width: none; }
  .tabs::-webkit-scrollbar { display: none; }
  .find-row { display: flex; gap: 8px; min-width: 0; }
  .find { flex: 1 1 auto; min-width: 0; max-width: none !important; }
  .ftoggle { display: none; flex: none; }
  .fc { min-width: 18px; padding: 0 5px; border-radius: var(--radius-pill); background: var(--neutral-chip); font-size: 11px; line-height: 18px; text-align: center; }
  .filters { display: flex; align-items: center; gap: 8px; min-width: 0; }
  .pick { flex: none; width: auto; padding-left: 10px; }
  /* Origin selects: a long region or country name is cut, not the row widened. */
  .og { max-width: 150px; text-overflow: ellipsis; }
  @container (max-width: 1460px) {
    .tbi { grid-template-columns: minmax(0, 1fr); }
    .ftoggle { display: inline-flex; }
    .filters { display: none; flex-wrap: wrap; }
    .filters.open { display: flex; }
    .filters > :global(*) { flex: 1 1 160px; min-width: 0; }
    .filters > :global(.ib) { flex: none; }
    .og { max-width: none; }
  }
</style>
