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
  // Verdicts (review/actions.ts): Approve (the public listing alone) is the primary, Deny listing the
  // other (the upload stays unlisted), and Delete removes one that breaks the rules; "Approve both" (listing and personal use) is quieter, and says so when personal use
  // will be denied for a wide emote. The rarer single decisions are in the inspector's More menu.
  // A denial or a deletion asks for a reason, which is optional. Every verdict leaves the view at
  // once and is sent after UNDO_MS: Undo in the bar at the foot (or U) takes it back before anything is sent.
  // Leaving the page sends what is waiting.
  //
  // The picked upload opens in the inspector: beside the list on very wide windows, otherwise in
  // a drawer (a bottom sheet on phones). Keys (review-keys.ts, shown in a line under the toolbar):
  // N or J next, K previous (and the arrows), Enter opens, A approves, B approves both, D denies
  // and then 1-9 sends a ready reason, P / Shift+P the single decisions, Delete deletes, X selects, U undoes,
  // Esc clears. Every filter (uploader, sort, order, origin) is in the one Filters popover.
  import { afterNavigate, goto } from '$app/navigation';
  import { page } from '$app/state';
  import { fetchWith, gql } from '$lib/api';
  import type { Person } from '$lib/components/user-filter';
  import { ready } from '$lib/emote';
  import { tick, untrack } from 'svelte';
  import { clean, count, iso } from '$lib/format';
  import type { ReviewQueueFacetsQuery, ReviewQueueOrder, ReviewSort, ReviewTab } from '$lib/gql/graphql';
  import { EMOTE, REQUEUE_EMOTES, REVIEW_QUEUE, REVIEW_QUEUE_FACETS, REVIEW_TOP_UPLOADERS, REVIEW_REASONS } from '$lib/queries';
  import Segmented from '$lib/components/Segmented.svelte';
  import Icon from '$lib/components/Icon.svelte';
  import ReviewInspector from '$lib/admin/ReviewInspector.svelte';
  import Bar from '$lib/admin/ui/Bar.svelte';
  import Dock from '$lib/admin/review/Dock.svelte';
  import { adminCounts } from '$lib/admin/shell/counts';
  import { fitSticky } from '$lib/admin/shell/fit';
  import { all as pickAll, EMPTY, extend as pickExtend, toggle as pickToggle, type Selection, type Step } from '$lib/components/browse/selection';
  import { blockedReason, partsOf, step, withheld, after, type Action, type Approvals, type Mode, type Reviewer } from '$lib/admin/queue';
  import { actionOfKey, allOf, asksReason, reasonOrNone, verdictLabel, verdictsFor } from '$lib/admin/review/actions';
  import type { Pick } from '$lib/admin/review/pick';
  import { countryName, facetOptions, flagSrc, onlyIn, originFilter, REGION_LABEL, SCRIPT_LABEL } from '$lib/admin/review/origin';
  import { popoverOpen } from '$lib/components/popover-open';
  import { keptFilters, loadFilters, loadView, restoredFilters, saveFilters, saveView, type View } from '$lib/admin/review/view';
  import ActiveFilters from '$lib/admin/review/ActiveFilters.svelte';
  import FocusView from '$lib/admin/review/FocusView.svelte';
  import LastVerdict from '$lib/admin/review/LastVerdict.svelte';
  import KeyHints from '$lib/admin/review/KeyHints.svelte';
  import QueueEmpty from '$lib/admin/review/QueueEmpty.svelte';
  import QueueGrid from '$lib/admin/review/QueueGrid.svelte';
  import QueueList from '$lib/admin/review/QueueList.svelte';
  import QueuePager from '$lib/admin/review/QueuePager.svelte';
  import ResolvedList from '$lib/admin/review/ResolvedList.svelte';
  import ReviewToolbar from '$lib/admin/review/ReviewToolbar.svelte';
  import Drawer from '$lib/admin/review/Drawer.svelte';
  import ReasonPicker from '$lib/admin/review/ReasonPicker.svelte';
  import { reasonTitle as titleOf, type Card } from '$lib/admin/review/queue-state';
  import { createVerdicts } from '$lib/admin/review/verdicts.svelte';
  import LoadGate from '$lib/tool/LoadGate.svelte';
  import { keyHints, moveOfKey, REVIEW_DETAIL_KEYS, REVIEW_KEYS, TYPING } from '$lib/admin/review-keys';
  import { registerShortcuts } from '$lib/shell/shortcuts.svelte';
  import { loader } from '$lib/tool/loader.svelte';
  import { fail, notify } from '$lib/tool/notices.svelte';
  import { can, session } from '$lib/tool/session.svelte';
  import { media, SMALL } from '$lib/media.svelte';
  import { BP, from } from '$lib/breakpoints';
  import { quiet } from '$lib/quiet';

  const shared = adminCounts();
  const PER_PAGE = 50;
  // The ready reasons staff keep (reviewReasons); none until they load, and none if that fails.
  let reasons = $state<string[]>([]);
  $effect(() => {
    void quiet(gql(REVIEW_REASONS, {}).then((r) => (reasons = r.reviewReasons)), 'review reasons');
  });
  const editReasons = can('review.settings');
  const reviewer = $derived<Reviewer>({ listing: can('emotes.review'), personal: can('emotes.review_personal'), remove: can('emotes.delete_any') });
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
  // The kept sort and filters come back once, when the address names none of its own.
  let restored = false;
  $effect(() => {
    if (restored || !session.me) return;
    restored = true;
    const back = restoredFilters(page.url.searchParams, loadFilters(me), resolved);
    // A page in the address stays (go() would drop it).
    if (back) void go({ ...back, page: page.url.searchParams.get('page') }, true);
  });
  // Resolved shows its decision list whatever the choice.
  const view = $derived<View | 'resolved'>(resolved ? 'resolved' : chosen);

  function go(next: Record<string, string | null>, replace = false) {
    const q = new URLSearchParams(page.url.searchParams);
    for (const [k, v] of Object.entries(next)) if (v) q.set(k, v); else q.delete(k);
    if (!('page' in next)) q.delete('page');
    // The sort and filters are kept for next time; a tab change resets them but isn't the reviewer's choice of them.
    if (!('tab' in next) && ['sort', 'order', 'region', 'country', 'script'].some((k) => k in next)) saveFilters(me, keptFilters((k) => q.get(k)));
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
  const clearFilters = () => go({ uploader: null, sort: null, order: null, region: null, country: null, script: null });
  // The same filters by name, on the line under the toolbar.
  const activeFilters = $derived([
    ...(uploader ? [{ key: 'uploader', name: 'Uploader', value: clean((L.data?.items ?? []).find((e) => e.owner?.id === uploader)?.owner?.displayName) || 'One uploader' }] : []),
    ...(origin.country ? [{ key: 'country', name: 'Country', value: origin.country === 'UNKNOWN' ? 'Unknown country' : countryName(origin.country), flag: flagSrc(origin.country) }] : []),
    ...(origin.region ? [{ key: 'region', name: 'Region', value: origin.region === 'UNKNOWN' ? 'Unknown region' : REGION_LABEL[origin.region] }] : []),
    ...(origin.script ? [{ key: 'script', name: 'Name script', value: `${SCRIPT_LABEL[origin.script]} names` }] : []),
  ]);
  const only = $derived(onlyIn(tab));
  // A link in the drawer to one group of uploads: show the queue it leads to.
  afterNavigate(({ type }) => {
    if (type === 'link') drawerOpen = false;
  });
  // The keys under the toolbar: what a reviewer presses all day, each also a button on screen.
  const hints = $derived(keyHints(mode, resolved, reasons.length));
  let filtersOpen = $state(false);

  // Verdicts waiting out their undo time, and the uploads in them.
  const verdictQueue = createVerdicts({
    mode: () => mode,
    resolved: () => resolved,
    data: () => L.data,
    set: (q) => L.set(q),
    reload: () => L.reload(),
    reread: (id) => void reread(id),
    changed: () => shared?.reload(),
    leave: (ids) => advance(ids),
    onbatch: () => (sel = EMPTY),
    restored: (back) => {
      if (view === 'focus' || drawerOpen) cur = back[0];
    },
  });
  const { waiting, decide, undoLatest, flush } = verdictQueue;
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
  /** Ctrl+click, a tick or X picks one; Shift picks from the last one picked or opened (else the current one) to here. */
  function pickOne(id: string, how: Pick) {
    pick(how === 'range' ? pickExtend(sel, ids(), id, cur) : pickToggle(sel, id));
  }
  /** Picked with the pointer: the card is also the current one, without opening the drawer over the list. */
  function pickClick(id: string, how: Pick) {
    pickOne(id, how);
    focusCard(id);
  }
  /** Shift+arrow: the current upload and the one moved to, and on from there. */
  function pickTo(id: string) {
    pick(pickExtend(sel.base ? sel : { ids: sel.ids, anchor: cur }, ids(), id));
    focusCard(id);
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
        // The card that had focus left before the next page came: focus the one shown now.
        if (!document.activeElement || document.activeElement === document.body) tick().then(() => !drawerOpen && view !== 'focus' && cur && focusCard(cur));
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
    // The next Shift+click starts here.
    if (!resolved) sel = { ids: sel.ids, anchor: id };
    if (view === 'focus') return;
    if (aside) focusCard(id);
    else drawerOpen = true;
  }

  /** Moving on without Shift ends the range being drawn out. */
  function endRange() {
    if (sel.base) sel = { ids: sel.ids, anchor: sel.anchor };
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

  function onkeydown(ev: KeyboardEvent) {
    // An emptied queue still takes U: its last verdict can be undone.
    if (ev.defaultPrevented || (!items.length && !waiting.size)) return;
    const openDialog = document.querySelector('dialog[open]');
    if (openDialog && !openDialog.hasAttribute('data-drawer')) return;
    // A popover (Filters) open: the keys are its, not the queue's.
    if (popoverOpen()) return;
    const t = ev.target as HTMLElement | null;
    if ((ev.ctrlKey || ev.metaKey) && !ev.altKey && ev.key.toLowerCase() === 'a' && !resolved && !t?.closest(TYPING)) {
      ev.preventDefault();
      pick(pickAll(sel, ids()));
      return;
    }
    if (ev.ctrlKey || ev.metaKey || ev.altKey) return;
    if (ev.key === 'Escape' && sel.ids.length && !openDialog && !t?.closest(TYPING)) {
      ev.preventDefault();
      sel = EMPTY;
      return;
    }
    if (t?.closest(TYPING)) return;
    const k = ev.key.toLowerCase();
    const onButton = !!t?.closest('a, button');
    const inPanel = !!openDialog || !!t?.closest('[data-inspector]');

    // Moving: N or J next and K previous, everywhere; the arrows by view (grid in two directions,
    // list up and down, focus and the inspector left and right).
    let delta: 1 | -1 | null = moveOfKey(ev.key, { shift: ev.shiftKey });
    if (delta === null && (view === 'focus' || inPanel)) delta = ev.key === 'ArrowRight' ? 1 : ev.key === 'ArrowLeft' ? -1 : null;
    if (delta === null && view !== 'focus' && !inPanel) {
      if (view === 'grid') {
        const next = step(ev.key, at, items.length, columns());
        if (next !== null && !(onButton && (ev.key === 'Home' || ev.key === 'End'))) {
          ev.preventDefault();
          if (ev.shiftKey) pickTo(items[next].id);
          else {
            endRange();
            focusCard(items[next].id);
          }
          return;
        }
      } else if (ev.key === 'ArrowDown' || ev.key === 'ArrowUp') {
        delta = ev.key === 'ArrowDown' ? 1 : -1;
        if (ev.shiftKey && !resolved) {
          ev.preventDefault();
          const to = items[at + delta];
          if (to) pickTo(to.id);
          return;
        }
      }
    }
    if (delta !== null) {
      ev.preventDefault();
      endRange();
      move(delta);
      return;
    }
    if (onButton && (ev.key === 'Enter' || ev.key === ' ')) return;
    if (k === 'u' && !ev.repeat && waiting.size) {
      ev.preventDefault();
      undoLatest();
      return;
    }
    const e = current;
    if (!e) return;
    if ((ev.key === 'Enter' || ev.key === ' ') && view !== 'focus' && !inPanel) {
      ev.preventDefault();
      openDetail(e.id);
    } else if (k === 'x' && !resolved && view !== 'focus' && !ev.repeat) {
      ev.preventDefault();
      pickOne(e.id, ev.shiftKey ? 'range' : 'toggle');
    } else if (!resolved && !ev.repeat) {
      const a = actionOfKey(ev.key, mode, reviewer, ev.shiftKey);
      if (a) {
        ev.preventDefault();
        // With uploads picked, a key decides on those, as the bar at the foot does. The inspector's keys stay its own upload's.
        if (sel.ids.length && view !== 'focus' && !inPanel) actMany(a);
        else act(e, a);
      }
    }
  }


  /** The queue is empty: focus the page's heading (made focusable here), so it isn't lost on the page body. */
  function focusHeading() {
    const h = document.querySelector<HTMLElement>('h1');
    if (!h) return;
    h.tabIndex = -1;
    h.focus({ preventScroll: true });
  }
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
      tick().then(focusHeading);
    }
  }

  function onbeforeunload(ev: BeforeUnloadEvent) {
    if (!waiting.size) return;
    ev.preventDefault();
    ev.returnValue = '';
  }

  // A denial or deletion: the reason dialog first (the reason may be left out).
  let asking = $state<{ es: Card[]; action: Action } | null>(null);
  function ask(es: Card[], action: Action) {
    asking = { es, action };
    reasonPicker.open();
  }
  /** Closed without a verdict (Escape, Cancel): focus goes back to the card it was opened from. */
  function reasonClosed() {
    // A verdict clears `asking` first; kept here, the title doesn't change while the dialog fades out.
    if (!asking) return;
    if (cur) tick().then(() => cur && focusCard(cur));
  }
  function submitReason(reason: string) {
    const a = asking;
    if (!a) return;
    asking = null;
    decide(a.es, a.action, reasonOrNone(reason));
  }
  const reasonTitle = $derived(titleOf(asking));

  /** A button or key on one upload. A second press right after a verdict is a double click: the upload that just came up can't have been looked at yet. */
  let decidedAt = -Infinity;
  function act(e: Card, a: Action) {
    if (performance.now() - decidedAt < 250) return;
    const why = blockedReason(a, e);
    if (why) return void notify(why, true);
    if (!asksReason(a) && !ready(e)) return void notify(`${iso(e.name)} is still processing.`, true);
    if (asksReason(a)) ask([e], a);
    else {
      decidedAt = performance.now();
      decide([e], a);
    }
  }
  /** The same verdict on every picked upload. */
  function actMany(a: Action) {
    if (performance.now() - decidedAt < 250) return;
    const list = items.filter((e) => picked.has(e.id) && (asksReason(a) || ready(e)) && !blockedReason(a, e) && !waiting.has(e.id));
    if (!list.length) return void notify('None of the selected uploads can take that.', true);
    if (asksReason(a)) ask(list, a);
    else {
      decidedAt = performance.now();
      decide(list, a);
    }
  }

  /** One upload read again in its place, and shown: a decision on it was refused because it changed since it was on screen. When it no longer belongs in this list, the list is read again. */
  async function reread(id: string) {
    try {
      const now = (await gql(EMOTE, { id })).emote;
      const q = L.data;
      const belongs = !!now && (resolved || (mode === 'personal' ? now.state === 'APPROVED' && now.approvals?.personalUse === 'PENDING' : now.state === 'PENDING'));
      if (!belongs || !q?.items.some((e) => e.id === id)) return void L.reload();
      L.set({ ...q, items: q.items.map((e) => (e.id === id ? { ...e, ...now } : e)) });
      await tick();
      focusCard(id);
    } catch (err) {
      fail(err);
    }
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
  const bulkActions = $derived(allOf(verdicts).filter((a) => a === verdicts.primary || a === verdicts.quiet || a === verdicts.negative || a === verdicts.remove));
</script>

<svelte:head><title>Review - Admin - cyex.tv</title></svelte:head>

<svelte:window {onkeydown} {onbeforeunload} onpagehide={() => flush(true)} />

{#snippet lastVerdict()}<LastVerdict last={verdictQueue.last} next={verdictQueue.next} undoable={waiting.size} onundo={undoLatest} />{/snippet}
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
      onreload={reread}
      {inDrawer}
      onclose={inDrawer ? () => (drawerOpen = false) : undefined}
      last={inDrawer ? lastVerdict : undefined}
      {only}
    />
  {/if}
{/snippet}

<div class="work" class:aside>
  <div class="col">
    <Bar title="Review queue" count={left !== null ? `${count(left)} left` : null}>
      {#snippet actions()}
        {#if !resolved}<div class="views"><Segmented label="View" size="s" iconOnly options={VIEW_OPTIONS} value={chosen} onchange={setView} /></div>{/if}
        {#if can('seasonal.review')}<a class="ui-btn secondary small reasons" href="/admin/review/seasonal" aria-label="Seasonal links" title="Seasonal links"><Icon name="link" size={15} /><span>Seasonal links</span></a>{/if}
        {#if editReasons}<a class="ui-btn secondary small reasons" href="/admin/review/reasons" aria-label="Review reasons" title="Review reasons"><Icon name="settings" size={15} /><span>Review reasons</span></a>{/if}
      {/snippet}
      {#snippet tools()}
        <ReviewToolbar tab={tab} tabs={TABS} q={p.get('q') ?? ''} bind:search {onsearch} bind:filtersOpen {filtersSet} {sort} {desc} {byText} {resolved} {origin} {regionOptions} {countryOptions} {scriptOptions} {uploader} {topUploaders}
          loading={L.loading} {go} onclear={clearFilters} onrefresh={() => L.reload()} />
      {/snippet}
    </Bar>
    {#if activeFilters.length}<ActiveFilters filters={activeFilters} onremove={(key) => go({ [key]: null })} onclear={() => go({ uploader: null, region: null, country: null, script: null })} />
    {:else if items.length}<KeyHints {hints} />{/if}
    <p class="sr-only" id="queue-keys">N or J moves to the next upload, K to the previous one; the arrow keys move too. Enter opens one. A approves the public listing, B approves listing and personal use, D or R denies the listing and Delete deletes: then a number key sends that ready reason and Enter sends none. P approves personal use only, Shift+P denies it. X selects uploads, Shift with an arrow key selects several, and the verdict keys then decide on all selected. U undoes the last verdict for 5 seconds. Question mark lists every key.</p>

    <LoadGate source={L} label="Loading queue…">
      {#snippet children()}
        {#if items.length === 0}
          <QueueEmpty filtered={!!(p.get('q') || uploader || originSet)} {resolved} {tab} onclear={() => { search = ''; void go({ q: null, uploader: null, sort: null, order: null, region: null, country: null, script: null }); }} />
        {:else if view === 'focus' && current}
          <FocusView emote={current} {place} {total} {hasPrev} {hasNext} onprev={() => move(-1)} onnext={() => move(1)} busy={waiting.has(current.id)} {mode} {reviewer}
            onact={(a) => current && act(current, a)} last={verdictQueue.last} undoNext={verdictQueue.next} undoable={waiting.size} onundo={undoLatest} next={items[at + 1] ?? null} {only} />
        {:else if view === 'resolved'}
          <ResolvedList {items} {cur} inspected={inspected?.id ?? null} loading={L.loading} bind:el={listEl} onfocus={(id) => (cur = id)} onopen={openDetail} onrequeue={requeue} />
        {:else if view === 'list'}
          <QueueList {items} {cur} inspected={inspected?.id ?? null} {picked} {subscribers} busy={null} {mode} {reviewer} loading={L.loading} bind:el={listEl}
            onfocus={(id) => (cur = id)} onopen={openDetail} onpick={pickClick} onact={act} />
        {:else}
          <QueueGrid {items} {cur} inspected={inspected?.id ?? null} {picked} {subscribers} busy={null} {mode} {reviewer} loading={L.loading} bind:el={listEl}
            onfocus={(id) => (cur = id)} onopen={openDetail} onpick={pickClick} onact={act} />
        {/if}
        {#if items.length && view !== 'focus'}
          <QueuePager {pages} {pageNo} perPage={PER_PAGE} {total} loading={L.loading} {go} />
        {/if}
      {/snippet}
    </LoadGate>

    {#if !resolved && view !== 'focus' && L.data}
      <Dock last={verdictQueue.last} next={verdictQueue.next} undoable={waiting.size} onundo={undoLatest} n={bulkActions.length ? sel.ids.length : 0} status={selNote} onclear={() => (sel = EMPTY)} onall={sel.ids.length < Math.min(items.length, 100) ? () => pick(pickAll(sel, ids())) : undefined}>
        {#if verdicts.remove}<button class="ui-btn danger" type="button" aria-label="Delete emotes" title="Delete: they break the rules (Delete)" onclick={() => actMany(verdicts.remove!)}><Icon name="trash" size={15} /></button>{/if}
        {#if verdicts.negative}<button class="ui-btn secondary" type="button" title="For all selected (D)" onclick={() => actMany(verdicts.negative!)}><Icon name={mode === 'personal' ? 'user-x' : 'eye-off'} size={15} />{verdictLabel(verdicts.negative, mode)}</button>{/if}
        {#if verdicts.quiet}<button class="ui-btn secondary" type="button" title="For all selected (B)" onclick={() => actMany(verdicts.quiet!)}><Icon name="check-check" size={15} />{verdictLabel(verdicts.quiet, mode)}</button>{/if}
        {#if verdicts.primary}<button class="ui-btn primary" type="button" title="For all selected (A)" onclick={() => actMany(verdicts.primary!)}><Icon name="check" size={15} />{verdictLabel(verdicts.primary, mode)} {count(sel.ids.length)}</button>{/if}
      </Dock>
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

<ReasonPicker bind:this={reasonPicker} onclose={reasonClosed} title={reasonTitle} action={asking?.action === 'delete' ? 'Delete' : 'Deny'} presets={reasons}
  hint={`${asking?.action === 'delete' ? 'For uploads that break the rules. Removes it everywhere and lowers the uploader’s standing. Staff can restore it for 7 days. ' : asking?.action === 'deny-listing' ? 'It stays unlisted: not in search, but anyone with the link can use it. ' : ''}The reason is optional and shown to ${asking && asking.es.length > 1 ? 'each' : 'the'} uploader.`} quick onsubmit={submitReason} />

<style>
  /* The queue, and on very wide windows the inspector beside it (the admin Split's shape). */
  .work { display: grid; grid-template-columns: minmax(0, 1fr); align-items: start; min-width: 0; }
  /* At least the window's height, so the bar at the foot stays there under a short list too. */
  .col { display: flex; flex-direction: column; min-width: 0; min-height: calc(100svh - var(--top-h) - 48px); margin-bottom: -48px; }
  .col > :global(*) { flex-shrink: 0; min-width: 0; }
  .col > :global(.dock) { margin-top: auto; }
  @media (min-width: 1600px) {
    .work.aside { grid-template-columns: minmax(0, 1fr) clamp(440px, 32%, 600px); column-gap: var(--aside-gap); margin: calc(-1 * var(--rail-gap)) 0 -48px; }
    .work.aside .col { min-height: calc(100svh - var(--top-h)); margin-bottom: 0; padding-top: var(--rail-gap); }
    .panel { position: sticky; top: var(--top-h); align-self: start; min-height: calc(100svh - var(--top-h)); min-width: 0;
      margin-right: calc(-1 * var(--page-pad)); border-left: 1px solid var(--border); background: var(--surface); }
    .panel:global([data-tall]) { position: relative; top: auto; }
  }
  .none { margin: 0; padding: 16px; font-size: var(--t-small); color: var(--dim); }

  /* Head actions: the view switch and the reasons link; the link drops its words on phones. */
  .views { min-width: 0; }
  @media (max-width: 639.98px) {
    .reasons span { display: none; }
    .reasons { width: var(--ctl-s, 32px); padding: 0; justify-content: center; }
  }
</style>
