<script lang="ts">
  // What happened on an account (7TV's activity feed): one row per change with an icon (added,
  // removed, renamed, paint or badge changed, an editor added or removed, …), a sentence with the
  // emote's picture and the names, who did it, and the date and time. Public. A filter bar narrows
  // it: what (Everything, Emotes, Sets, Cosmetics, Editors) and by whom (UserFilter: focused empty,
  // the people with the most lines here, the owner first; typing, the people search). How far back
  // (owner rule, 2026/11/22): everyone sees the latest 100 lines, all time, on one page ("Latest
  // 100"; the API holds the same cap); the owner and staff (`full`) get numbered pages of 100 like
  // the emote grids (2026/11/30) and a date range (DateRangePicker: all time, last 7/30/90 days,
  // or from and to). The API pages with a cursor and can't count the feed, so the pages are found
  // as they are read: each page's start is kept, the switcher says "of 4+" while there is more,
  // and jumping ahead reads the pages in between. The filters and the page live in the address
  // (?k=, ?by=, ?page=, and for `full` ?from= ?to=), so a view can be shared.
  import RetryNote from '$lib/components/RetryNote.svelte';
  import { quiet } from '$lib/quiet';
  import { onMount, untrack } from 'svelte';
  import { goto } from '$app/navigation';
  import { page } from '$app/state';
  import Pagination from '$lib/components/Pagination.svelte';
  import { readPage } from '$lib/components/pagination';
  import Problem from '$lib/components/Problem.svelte';
  import Segmented from '$lib/components/Segmented.svelte';
  import State from '$lib/components/State.svelte';
  import { loadCatalog, type Catalog } from '$lib/cosmetics/store.svelte';
  import { fetchWith, gql } from '$lib/api';
  import UserFilter from '$lib/components/UserFilter.svelte';
  import type { Person } from '$lib/components/user-filter';
  import { ACTIVITY_TOP_ACTORS } from '$lib/queries';
  import PageHead from '$lib/tool/PageHead.svelte';
  import { FEED_PAGE, filterOf, loadActivityPage, type ActivityItem, type ActivityQuery } from '../activity';
  import ActivityRows from '../ActivityRows.svelte';
  import { profileOf } from '../data.svelte';
  import DateRangePicker from '../DateRangePicker.svelte';
  import { ALL_TIME, fromQuery, rangeOf, toQuery, type DayRange } from '../range';


  let { accountId, name = '', full = false }: { accountId: string; name?: string; full?: boolean } = $props();

  type Group = NonNullable<ActivityQuery['group']>;
  const GROUPS: { value: Group; label: string }[] = [
    { value: 'all', label: 'Everything' },
    { value: 'emotes', label: 'Emotes' },
    { value: 'sets', label: 'Sets' },
    { value: 'cosmetics', label: 'Cosmetics' },
    { value: 'editors', label: 'Editors' },
  ];
  const isGroup = (v: string | null): v is Group => GROUPS.some((g) => g.value === v);

  // The filters, read from the address.
  const q = $derived(page.url.searchParams);
  const group = $derived<Group>(isGroup(q.get('k')) ? (q.get('k') as Group) : 'all');
  const actor = $derived(q.get('by') ?? '');
  const range = $derived<DayRange>(full ? fromQuery(q) : ALL_TIME);
  const query = $derived<ActivityQuery>({ group, actor: actor || null, ...rangeOf(range) });
  const filtered = $derived(group !== 'all' || !!actor || !!range.from || !!range.to);

  // Who can be picked under "By": the owner and the account's editors (public, names only).
  let editors = $state<{ id: string; displayName: string }[]>([]);
  let editorsFailed = $state(false);
  function loadEditors() {
    editorsFailed = false;
    void quiet(profileOf(accountId).then((p) => (editors = p?.editors ?? [])), 'activity editors', () => (editorsFailed = true));
  }
  onMount(() => {
    loadEditors();
    void quiet(loadCatalog().then((c) => (catalog = c)), 'cosmetics catalog');
  });
  // The "By" filter: the owner first, then whoever has the most lines under the other filters;
  // the editors when nobody has any.
  const asPerson = (a: { id: string; displayName: string; avatar?: string | null }): Person => ({ account: a, identities: [] });
  const owner = $derived<Person[]>(name ? [asPerson({ id: accountId, displayName: name })] : []);
  const editorPeople = $derived(editors.filter((e) => e.id !== accountId).map(asPerson));
  const editorIds = $derived(new Set(editors.map((e) => e.id)));
  const topKey = $derived(`${accountId}|${group}|${query.since ?? ''}|${query.until ?? ''}`);
  async function topActors(signal: AbortSignal): Promise<Person[]> {
    const { groups, since, until } = filterOf({ ...query, actor: null });
    const r = await gql(ACTIVITY_TOP_ACTORS, { accountId, filter: { groups, since, until }, limit: 5 }, fetchWith(signal));
    return r.activityTopActors;
  }
  const flagOf = (p: Person) => (p.account.id === accountId ? 'Owner' : editorIds.has(p.account.id) ? 'Editor' : null);

  function set(next: Record<string, string | null>) {
    const url = new URL(page.url);
    for (const [k, v] of Object.entries(next)) {
      if (v) url.searchParams.set(k, v);
      else url.searchParams.delete(k);
    }
    url.searchParams.delete('page'); // a new filter starts at the first page
    goto(url, { replaceState: true, keepFocus: true, noScroll: true });
  }
  const setRange = (r: DayRange) => set({ from: null, to: null, ...toQuery(r) });
  const reset = () => set({ k: null, by: null, from: null, to: null });

  // On a phone the five groups scroll sideways; an edge fades where there is more to reach.
  let strip = $state<HTMLDivElement>();
  let fadeStart = $state(false);
  let fadeEnd = $state(false);
  // The Segmented control is what scrolls (it caps itself at the width it has).
  const scroller = () => strip?.firstElementChild as HTMLElement | null | undefined;
  function edges() {
    const el = scroller();
    if (!el) return;
    fadeStart = el.scrollLeft > 1;
    fadeEnd = el.scrollLeft + el.clientWidth < el.scrollWidth - 1;
  }
  $effect(() => {
    const el = strip && scroller();
    if (!el) return;
    const ro = new ResizeObserver(edges);
    ro.observe(el);
    el.addEventListener('scroll', edges, { passive: true });
    edges();
    return () => {
      ro.disconnect();
      el.removeEventListener('scroll', edges);
    };
  });

  let items = $state<ActivityItem[]>([]);
  let first = $state(true);
  let busy = $state(false);
  let problem = $state('');
  let catalog = $state<Catalog | null>(null);
  // Where each page starts (page 1 at the top); a page past the known ones is reached by reading
  // the ones in between. `ended`: the last page is known.
  let starts = $state<(string | null)[]>([null]);
  let ended = $state(false);
  let shownPage = $state(1);
  /** The feed goes on past the latest 100 but this viewer doesn't page there. */
  let capped = $state(false);
  const last = $derived(full ? starts.length : 1);
  const wanted = $derived(full ? readPage(page.url.searchParams.get('page')) : 1);
  // Answers for an older filter or page are dropped; 	arget is the page being read.
  let round = 0;
  let target = 1;

  async function show(p: number, fresh = false) {
    const mine = ++round;
    target = p;
    busy = true;
    problem = '';
    if (fresh) {
      starts = [null];
      ended = false;
    }
    try {
      // Read forward to the page asked for (or the last there is).
      let at = Math.min(p, starts.length);
      let got = await loadActivityPage(accountId, starts[at - 1], query, FEED_PAGE, fetch);
      while (mine === round && at < p && got.next !== null) {
        starts[at] = got.next;
        at++;
        got = await loadActivityPage(accountId, starts[at - 1], query, FEED_PAGE, fetch);
      }
      if (mine !== round) return;
      // A page that turns out empty (the rest of the feed was hidden): the one before is the last.
      if (!got.items.length && at > 1) {
        starts = starts.slice(0, at - 1);
        ended = true;
        busy = false;
        return show(at - 1);
      }
      items = got.items;
      shownPage = at;
      if (full) {
        if (got.next !== null) starts[at] = got.next;
        else {
          starts = starts.slice(0, at);
          ended = true;
        }
        if (at !== wanted) void goto(hrefFor(at), { replaceState: true, noScroll: true, keepFocus: true });
      } else capped = got.next !== null;
    } catch (e) {
      if (mine !== round) return;
      problem = e instanceof Error ? e.message : 'Couldn’t load activity. Try again.';
    } finally {
      if (mine === round) {
        busy = false;
        first = false;
      }
    }
  }

  // A new filter starts the feed over.
  $effect(() => {
    void query.group; void query.actor; void query.since; void query.until; void full;
    untrack(() => {
      first = true;
      void show(wanted, true);
    });
  });
  // Back and forward (or a page link) change ?page=.
  $effect(() => {
    const p = wanted;
    untrack(() => {
      if (!first && p !== shownPage && p !== target) void show(p);
    });
  });

  let top = $state<HTMLElement>();
  const hrefFor = (p: number) => {
    const url = new URL(page.url);
    if (p > 1) url.searchParams.set('page', String(p));
    else url.searchParams.delete('page');
    return `${url.pathname}${url.search}${url.hash}`;
  };
  async function toPage(p: number) {
    void show(p);
    await goto(hrefFor(p), { noScroll: true, keepFocus: true });
    top?.scrollIntoView({ block: 'start', behavior: 'instant' });
  }</script>

<PageHead title="Activity" line={full ? 'Recent changes to sets, emotes, cosmetics, and editors.' : 'Latest 100 changes to sets, emotes, cosmetics, and editors.'} />

<div class="bar ui-compact" role="group" aria-label="Filter activity">
  <div class="groups" class:fade-start={fadeStart} class:fade-end={fadeEnd} bind:this={strip}><Segmented label="Show" size="s" options={GROUPS} value={group} onchange={(v) => set({ k: v === 'all' ? null : v })} /></div>
  <UserFilter id="activity-by" label="By" value={actor} onchange={(id) => set({ by: id || null })} top={topActors} {topKey}
    pinned={owner} fallback={editorPeople} flag={flagOf} name={actor === accountId ? name : null} />
  <div class="when">
    {#if full}<DateRangePicker value={range} onchange={setRange} />{:else}<span class="cap" data-testid="activity-cap">Latest 100</span>{/if}
  </div>
</div>
{#if editorsFailed}
  <RetryNote onretry={loadEditors}>Couldn’t load editors for the “By” filter.</RetryNote>
{/if}

{#if first}
  <State kind="loading" title="Loading activity…" />
{:else if problem && !items.length}
  <Problem cause="server" onretry={() => show(wanted, true)} />
{:else if !items.length}
  {#if filtered}
    <State title="Nothing matches.">
      {full ? 'No activity in this date range. Try another range, or show everything.' : 'No matching activity in the latest 100 changes. Show everything instead.'}
      {#snippet actions()}<button class="ui-btn secondary small" type="button" onclick={reset}>Show everything</button>{/snippet}
    </State>
  {:else}
    <State title="No activity yet.">Changes to sets, emotes, cosmetics, and editors appear here.</State>
  {/if}
{:else}
  <div class="rows" class:dim={busy} bind:this={top}><ActivityRows {items} {catalog} subject={accountId} /></div>
  {#if problem}<RetryNote onretry={() => show(shownPage)}>{problem}</RetryNote>{/if}
  <div class="foot">
    {#if capped}<p class="ui-hint end">Showing the latest 100 changes. Older changes aren’t shown.</p>
    {:else if full}<Pagination page={shownPage} {last} more={!ended} href={hrefFor} onpage={toPage} {busy} label="Activity pages" />{/if}
  </div>
{/if}

<style>
  /* One line, one vertical centre: every control is 32px high (44px on phones). */
  .bar { display: flex; flex-wrap: wrap; align-items: center; gap: 10px 16px; margin: 0 0 16px; }
  .bar > :global(*) { align-self: center; }
  .when { display: flex; align-items: center; margin-left: auto; }
  .cap { display: inline-flex; align-items: center; height: var(--ctl-s, 32px); font: var(--t-fine) var(--font-mono); font-variant-numeric: tabular-nums; color: var(--muted); }
  .end { margin: 0; text-align: center; }
  .foot { padding: 20px 0 0; }
  .foot:empty { display: none; }
  .rows { scroll-margin-top: calc(var(--top-h) + 16px); }
  .dim { opacity: .6; transition: opacity var(--fast); }
  @media (max-width: 639.98px) {
    .bar { gap: 10px; }
    /* Five groups don't fit a phone: they scroll sideways, edge to edge, without a bar. */
    .groups { width: calc(100% + 2 * var(--page-pad)); margin-inline: calc(-1 * var(--page-pad)); padding-inline: var(--page-pad);
      overflow-x: auto; scrollbar-width: none; overscroll-behavior-x: contain; }
    .groups::-webkit-scrollbar { display: none; }
    .groups { -webkit-mask-image: linear-gradient(90deg, transparent, #000 var(--fs, 0px), #000 calc(100% - var(--fe, 0px)), transparent);
      mask-image: linear-gradient(90deg, transparent, #000 var(--fs, 0px), #000 calc(100% - var(--fe, 0px)), transparent); }
    .groups.fade-start { --fs: 28px; }
    .groups.fade-end { --fe: 28px; }
    .groups :global([role='radiogroup']) { width: max-content; }
  }
</style>
