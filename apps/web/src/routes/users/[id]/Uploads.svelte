<script lang="ts">
  // A creator's uploads in numbered pages of 50 (2026/11/30, instead of Load more): the page in
  // the address (?page=) renders with the load; another page, or New, is fetched here. The page
  // keys this on the creator, so a new creator starts from scratch (no reset effect). The tiles
  // get the tile menu: add to your sets, and Delete emote for who may delete it.
  import { goto } from '$app/navigation';
  import { page } from '$app/state';
  import { tick, untrack } from 'svelte';
  import { SvelteSet } from 'svelte/reactivity';
  import { ApiError, gql } from '$lib/api';
  import EmoteGrid from '$lib/components/EmoteGrid.svelte';
  import Pagination from '$lib/components/Pagination.svelte';
  import { pageCount, readPage, UPLOADS_PER_PAGE as PER_PAGE } from '$lib/components/pagination';
  import { deleteRule, type MenuExtras } from '$lib/components/browse/menu-extras.svelte';
  import State from '$lib/components/State.svelte';
  import Segmented from '$lib/components/Segmented.svelte';
  import type { CardEmote } from '$lib/components/EmoteTile.svelte';
  import Icon from '$lib/components/Icon.svelte';
  import { count } from '$lib/format';
  import PageHead from '$lib/tool/PageHead.svelte';
  import { SEARCH_BY_OWNER } from '$lib/queries';

  type Sort = 'top' | 'new';
  let { id, name, first, total: firstTotal, firstPage = 1 }: { id: string; name: string; first: CardEmote[]; total: number; firstPage?: number } = $props();

  let sort = $state<Sort>('top');
  // What is shown: the sort and page it is for, its emotes and the total the API counted.
  // svelte-ignore state_referenced_locally
  let shownFor = $state({ sort: 'top' as Sort, page: firstPage });
  let items = $state.raw<CardEmote[]>(untrack(() => first));
  let total = $state(untrack(() => firstTotal));
  let loading = $state(false);
  let failed = $state('');
  const gone = new SvelteSet<string>();

  const last = $derived(pageCount(total, PER_PAGE));
  // The page the address asks for (clamped once the total is known).
  const wanted = $derived(readPage(page.url.searchParams.get('page'), last));

  // The in-page filter looks through this page.
  let filter = $state('');
  const needle = $derived(filter.trim().toLowerCase());
  const visible = $derived(items.filter((e) => !gone.has(e.id)));
  const shown = $derived(needle ? visible.filter((e) => e.name.toLowerCase().includes(needle)) : visible);

  const message = (e: unknown) => (e instanceof ApiError ? e.message : 'Couldn’t load uploads. Try again.');

  async function load(s: Sort, p: number, quiet = false) {
    if (!quiet) loading = true;
    failed = '';
    try {
      const got = (await gql(SEARCH_BY_OWNER, { owner: id, page: p, perPage: PER_PAGE, sort: s === 'new' ? 'NEW' : 'TOP' })).searchEmotes;
      if (s !== sort || p !== wanted) return; // moved on while this loaded
      items = got.items.filter((e) => !gone.has(e.id));
      total = got.total;
      shownFor = { sort: s, page: p };
    } catch (e) {
      failed = message(e);
    } finally {
      loading = false;
    }
  }

  // The address or the order changed: fetch that page.
  $effect(() => {
    const s = sort;
    const p = wanted;
    if (s === shownFor.sort && p === shownFor.page) return;
    void untrack(() => load(s, p));
  });

  let top = $state<HTMLElement>();
  const hrefFor = (p: number) => {
    const url = new URL(page.url);
    if (p > 1) url.searchParams.set('page', String(p));
    else url.searchParams.delete('page');
    return `${url.pathname}${url.search}${url.hash}`;
  };
  async function toPage(p: number) {
    await goto(hrefFor(p), { noScroll: true, keepFocus: true });
    await tick();
    top?.scrollIntoView({ block: 'start', behavior: 'instant' });
    top?.querySelector<HTMLElement>('.tile')?.focus({ preventScroll: true });
  }

  // Changing the order starts again at the first page.
  function reorder(s: Sort) {
    sort = s;
    if (wanted !== 1) void goto(hrefFor(1), { noScroll: true, keepFocus: true, replaceState: true });
  }

  const mayDelete = deleteRule();
  const extras: MenuExtras = {
    deletable: (e) => mayDelete(e),
    ondeleted: (eid) => {
      gone.add(eid);
      total = Math.max(0, total - 1);
      refill();
    },
  };
  // After a delete the next page's first emotes move up so this page stays full: the page is read
  // again once the deletes settle (one read for a quick run of them); `gone` keeps the deleted
  // ones out in case the read raced them. An emptied last page falls back to the one before
  // (`wanted` is clamped to the new last page).
  let refillTimer: ReturnType<typeof setTimeout> | undefined;
  function refill() {
    clearTimeout(refillTimer);
    refillTimer = setTimeout(() => {
      if (loading) return refill();
      const p = Math.min(shownFor.page, last);
      if (p === wanted) void load(shownFor.sort, p, true);
    }, 400);
  }
  $effect(() => () => clearTimeout(refillTimer));
</script>

<section aria-label="Uploaded emotes" bind:this={top}>
  <PageHead title="Uploaded emotes" line="{count(total)} {total === 1 ? 'emote' : 'emotes'}." />
  <div class="bar">
    <label class="find">
      <span class="sr-only">Filter uploads</span>
      <Icon name="search" size={16} />
      <input class="input" type="search" placeholder="Filter this page…" bind:value={filter} autocomplete="off" />
    </label>
    <Segmented
      label="Sort uploads"
      options={[{ value: 'top', label: 'Top' }, { value: 'new', label: 'New' }]}
      value={sort}
      onchange={reorder}
    />
  </div>
  {#if failed}<p class="ui-error" role="alert">{failed}</p>{/if}
  {#if total === 0 && visible.length === 0}
    <State title="No public emotes yet."><bdi>{name}</bdi> hasn’t published any public emotes yet.</State>
  {:else if shown.length === 0 && needle}
    <State title="Nothing matches “{filter.trim()}”.">
      No emotes on this page match{#if last > 1}; other pages may{/if}.
      {#snippet actions()}
        <button class="btn btn-s" type="button" onclick={() => (filter = '')}>Clear filter</button>
      {/snippet}
    </State>
  {:else}
    <div class:dim={loading}>
      <EmoteGrid items={shown} creator={false} eager={12} label="Emotes by {name}" menu={extras} />
    </div>
  {/if}
  <div class="foot"><Pagination page={shownFor.page} {last} href={hrefFor} onpage={toPage} busy={loading} {total} perPage={PER_PAGE} label="Upload pages" /></div>
</section>

<style>
  .bar { display: flex; flex-wrap: wrap; align-items: center; gap: 12px 16px; margin-bottom: 20px; }
  .bar :global([role='radiogroup']) { margin-left: auto; }
  .find { position: relative; display: block; flex: 0 1 280px; min-width: 0; }
  .find :global(svg) { position: absolute; left: 12px; top: 50%; translate: 0 -50%; color: var(--muted); pointer-events: none; }
  .find .input { width: 100%; height: var(--ctl-h); padding-left: 36px; }
  @media (max-width: 639.98px) { .find { flex-basis: 100%; order: 3; } }
  .foot { padding: 24px 0 0; }
  .foot:empty { display: none; }
  .dim { opacity: .6; transition: opacity var(--fast); }
  section { scroll-margin-top: calc(var(--top-h) + 16px); }
</style>
