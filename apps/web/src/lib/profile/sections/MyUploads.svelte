<script lang="ts">
  // Your uploads on your own profile: every state (pending, rejected and taken-down ones carry a
  // note in the tile's corner), each tile opening its edit page. Others see the public Uploads.
  // An editor with Manage on the account (ADR 0014) gets the same list of the owner's emotes
  // (`accountId`, through accountEmotes), and Upload links to "Upload as" them when they may.
  // Numbered pages (?page=, 2026/11/30) of UPLOAD_ROWS whole rows of the columns the grid makes
  // (2026/12/05, as browse), and the tile menu with Delete emote (asked first).
  import { onMount, tick, untrack } from 'svelte';
  import { goto } from '$app/navigation';
  import { page as here } from '$app/state';
  import { gql } from '$lib/api';
  import Pagination from '$lib/components/Pagination.svelte';
  import { pageCount, readPage } from '$lib/components/pagination';
  import { columnsFor, DEFAULT_COLUMNS, pageHolding, perPageFor, tileSpec, UPLOAD_ROWS, uploadColumns } from '$lib/components/browse/params';
  import { deleteRule, type MenuExtras } from '$lib/components/browse/menu-extras.svelte';
  import EmoteGrid from '$lib/components/EmoteGrid.svelte';
  import type { CardEmote } from '$lib/components/EmoteTile.svelte';
  import Icon from '$lib/components/Icon.svelte';
  import Problem from '$lib/components/Problem.svelte';
  import State from '$lib/components/State.svelte';
  import { clean, count, iso } from '$lib/format';
  import type { MyEmotesQuery } from '$lib/gql/graphql';
  import { ACCOUNT_EMOTES, IMPORT_SOURCES, MY_EMOTES } from '$lib/queries';
  import { openImport } from '$lib/import/import.svelte';
  import { whyNot, type Source } from '$lib/import/flow';
  import PageHead from '$lib/tool/PageHead.svelte';
  import { STATE_LABEL } from '$lib/tool/state';

  type Item = MyEmotesQuery['myEmotes']['items'][number];

  type Props = {
    /** Someone else's account you manage emotes on; yours when left out. */
    accountId?: string;
    name?: string;
    /** You may upload for that account. */
    canUpload?: boolean;
  };
  let { accountId, name = '', canUpload = true }: Props = $props();
  const uploadHref = $derived(accountId ? `/me/upload?for=${encodeURIComponent(accountId)}` : '/me/upload');

  let items = $state<Item[]>([]);
  let total = $state(0);
  let first = $state(true);
  let busy = $state(false);
  let problem = $state('');

  // The page shown, and the one the address asks for (clamped once the total is known).
  let shownPage = $state(0);
  // The columns the grid makes (measured below; what it measured last time until then), the page
  // size that gives, the size the shown page was read at, and what was last asked for.
  let cols = $state<number | null>(uploadColumns.get());
  const per = $derived(perPageFor(cols ?? DEFAULT_COLUMNS, UPLOAD_ROWS));
  let loadedPer = $state(0);
  let asked = { page: 0, per: 0 };
  const last = $derived(pageCount(total, per));
  const wanted = $derived(readPage(here.url.searchParams.get('page'), first ? undefined : last));

  // Deleted here: kept out of any page that loads afterwards, in case it was read before the
  // deletion landed.
  const gone = new Set<string>();

  async function load(p: number, quiet = false) {
    const size = per;
    asked = { page: p, per: size };
    if (!quiet) busy = true;
    problem = '';
    try {
      const r = accountId
        ? (await gql(ACCOUNT_EMOTES, { accountId, page: p, perPage: size })).accountEmotes
        : (await gql(MY_EMOTES, { page: p, perPage: size })).myEmotes;
      items = r.items.filter((e) => !gone.has(e.id));
      total = r.total;
      shownPage = p;
      loadedPer = size;
    } catch (e) {
      problem = e instanceof Error ? e.message : 'Couldn’t load uploads. Try again.';
    } finally {
      busy = false;
      first = false;
    }
  }
  const more = () => load(wanted);
  // Back and forward (or a page link) change the address: read that page. So does a change of
  // columns: the address first moves to the page holding the emote that was first (a replace, so
  // Back skips it).
  $effect(() => {
    const p = wanted;
    const size = per;
    if (first || busy) return;
    untrack(() => {
      if (p === asked.page && size === asked.per) return;
      if (p === shownPage && size !== loadedPer) {
        const holding = Math.min(pageHolding((p - 1) * loadedPer, size), pageCount(total, size));
        if (holding !== p) return void goto(hrefFor(holding), { noScroll: true, keepFocus: true, replaceState: true });
      }
      void load(p);
    });
  });

  // The columns the grid makes: its own track count when it is drawn, else from the width.
  let box = $state<HTMLElement>();
  function measure() {
    if (!box) return;
    const grid = box.querySelector('ul.grid');
    const tracks = grid ? getComputedStyle(grid).gridTemplateColumns : '';
    let n = tracks && tracks !== 'none' ? tracks.trim().split(/\s+/).length : 0;
    if (!n && box.clientWidth) {
      const tile = Number.parseFloat(getComputedStyle(document.documentElement).getPropertyValue('--emote-tile')) || undefined;
      const { min, gap } = tileSpec(window.innerWidth, tile);
      n = columnsFor(box.clientWidth, min, gap);
    }
    if (!n) return;
    cols = n;
    uploadColumns.set(n);
  }

  let top = $state<HTMLElement>();
  const hrefFor = (p: number) => {
    const url = new URL(here.url);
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

  const mayDelete = deleteRule();
  const extras: MenuExtras = {
    deletable: (e) => mayDelete(e),
    ondeleted: (id) => {
      gone.add(id);
      items = items.filter((e) => e.id !== id);
      total = Math.max(0, total - 1);
      refill();
    },
  };
  // After a delete the next page's first emotes move up so this page stays full: the page is read
  // again once the deletes settle (one read for a quick run of them). If it was the last page and
  // is now empty, the one before it is shown.
  let refillTimer: ReturnType<typeof setTimeout> | undefined;
  function refill() {
    clearTimeout(refillTimer);
    refillTimer = setTimeout(() => {
      if (busy) return refill();
      void load(Math.min(shownPage || 1, last), true);
    }, 400);
  }
  $effect(() => () => clearTimeout(refillTimer));
  // Your own uploads: "Import from other platforms" (ADR 0043) when some platform can be used,
  // otherwise a quiet line saying why. Asked together with the first page, so both appear at once.
  let sources = $state<Source[] | null>(null);
  const canImport = $derived(!!sources?.some((s) => s.available));
  const importWhy = $derived(sources && sources.length && !canImport ? sources.map((s) => `${s.name}: ${whyNot(s)}`).join(' ') : '');
  onMount(() => {
    measure();
    const ro = new ResizeObserver(measure);
    if (box) ro.observe(box);
    if (accountId) void more();
    else {
      first = true;
      const sourcesAsked = gql(IMPORT_SOURCES, {}).then((r) => (sources = r.importSources)).catch(() => (sources = []));
      void Promise.all([sourcesAsked, more()]);
    }
    return () => ro.disconnect();
  });

  // Only what needs attention gets a note; approved emotes are the normal case.
  const note = (e: CardEmote) => {
    const s = (e as Item).state;
    return s && s !== 'APPROVED' ? STATE_LABEL[s].toLowerCase() : undefined;
  };
</script>

<PageHead title="Uploaded emotes" line={first ? ' ' : `${count(total)} ${total === 1 ? 'emote' : 'emotes'}. ${accountId ? `You manage ${iso(clean(name))}’s emotes. Pending emotes are on their profile but not in search until a moderator reviews them.` : 'Pending emotes are on your profile but not in search until a moderator reviews them.'}`}>
  {#snippet actions()}
    <span class="acts">
      {#if canUpload}<a class="btn btn-s" href={uploadHref}><Icon name="upload" size={15} />Upload</a>{/if}
      {#if !accountId && canImport}<button class="btn btn-s" type="button" onclick={openImport}><Icon name="download" size={15} />Import from other platforms</button>{/if}
    </span>
  {/snippet}
</PageHead>
{#if importWhy && !first}<p class="why">Importing from other platforms isn’t possible right now. {importWhy}</p>{/if}

<div bind:this={box}>
{#if first}
  <EmoteGrid items={[]} loading skeletons={per} creator={false} />
{:else if problem && !items.length}
  <Problem cause="server" onretry={more} />
{:else if !items.length}
  <State title="No emotes yet">
    {accountId ? 'Emotes uploaded for this account appear here.' : 'Uploaded emotes appear here and can be added to your sets right away.'}
    {#snippet actions()}{#if canUpload}<a class="btn btn-s btn-primary" href={uploadHref}><Icon name="upload" size={15} />Upload an emote</a>{/if}{/snippet}
  </State>
{:else}
  <div class="grid-top" class:dim={busy} bind:this={top}>
    <EmoteGrid {items} creator={false} eager={12} label={accountId ? `${clean(name)}’s emotes` : 'Your emotes'} href={(e) => `/me/emotes/${e.id}`} {note} menu={extras} />
  </div>
  {#if problem}<p class="ui-error" role="alert">{problem}</p>{/if}
  <div class="foot"><Pagination page={shownPage || wanted} {last} href={hrefFor} onpage={toPage} {busy} {total} perPage={per} label="Upload pages" /></div>
{/if}
</div>

<style>
  /* Upload stays where it is when Import appears: the row grows away from it (left on wide screens). */
  .acts { display: flex; flex-wrap: wrap; align-items: center; gap: 8px; }
  @media (min-width: 640px) { .acts { flex-direction: row-reverse; } }
  .why { margin: -12px 0 20px; max-width: 72ch; color: var(--dim); font-size: var(--text-hint); }
  .foot { padding: 24px 0 0; }
  .foot:empty { display: none; }
  .grid-top { scroll-margin-top: calc(var(--top-h) + 16px); }
  .dim { opacity: .6; transition: opacity var(--fast); }
</style>
