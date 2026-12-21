<script lang="ts">
  // The browse page, in the Workspace layout (redesign, 2026/11/21). Signed in, three columns: the
  // set rail on the left (SetRail: every set you can add to, the target picked there), the grid in
  // the middle (sort, search, filters, Select; a + on every tile adds to the target), and from
  // 1280px the tray on the right (TargetTray: what the target holds, live). Under 900px the rail
  // is a bottom sheet opened from the "Adding to" button. Signed out the grid has the full width
  // and a short line offers sign in; sorting, filters and search work the same. Every filter
  // lives in the address (params.ts).
  import { goto, invalidate, replaceState } from '$app/navigation';
  import { navigating, page } from '$app/state';
  import { tick, untrack } from 'svelte';
  import Chip from '$lib/components/Chip.svelte';
  import Pagination from '$lib/components/Pagination.svelte';
  import { pageCount } from '$lib/components/pagination';
  import IconButton from '$lib/components/IconButton.svelte';
  import { randomEmoteId } from '$lib/components/browse/random';
  import { gql } from '$lib/api';
  import { SEARCH } from '$lib/queries';
  import Icon, { type IconName } from '$lib/components/Icon.svelte';
  import Segmented from '$lib/components/Segmented.svelte';
  import Popover from '$lib/components/Popover.svelte';
  import BrowseFilters from '$lib/components/browse/BrowseFilters.svelte';
  import WindowMenu from '$lib/components/browse/WindowMenu.svelte';
  import BrowseGrid from '$lib/components/browse/BrowseGrid.svelte';
  import { personal } from '$lib/personal/lists.svelte';
  import SelectBar from '$lib/components/browse/SelectBar.svelte';
  import SetRail from '$lib/components/browse/SetRail.svelte';
  import TargetTray from '$lib/components/browse/TargetTray.svelte';
  import BottomSheet from '$lib/components/BottomSheet.svelte';
  import { target as sets, setLabel } from '$lib/components/browse/target.svelte';
  import { all, CAP, EMPTY, toggle, type Selection, type Step } from '$lib/components/browse/selection';
  import { session } from '$lib/tool/session.svelte';
  import Problem from '$lib/components/Problem.svelte';
  import State from '$lib/components/State.svelte';
  import {
    CLEARED,
    apiVars,
    MAX_COLUMNS,
    MAX_PAGES,
    ROWS,
    WINDOWS,
    active as activeOf,
    change,
    colsCookie,
    columnsFor,
    gridColumns,
    pageHolding,
    parse,
    perPageFor,
    readCols,
    shownPerPage,
    tileSpec,
    toSearch,
    without,
    type Active,
    type Browse,
    type Sort,
  } from '$lib/components/browse/params';
  import { clean, count, iso } from '$lib/format';
  import SearchField from '$lib/components/browse/SearchField.svelte';
  import { registerShortcuts } from '$lib/shell/shortcuts.svelte';
  import { BROWSE_KEYS, SELECT_KEYS } from '$lib/components/browse/keys';

  let { data } = $props();
  // Rendered on the server without deleted emotes (no session there): ask again from the browser.
  $effect(() => {
    if (data.late) void invalidate('app:search');
  });

  // The keys of the emote grid and of Select mode, in the shortcut sheet.
  $effect(() => {
    const a = registerShortcuts(BROWSE_KEYS);
    const b = registerShortcuts(SELECT_KEYS);
    return () => (a(), b());
  });

  const view = $derived(data.view);
  const q = $derived(clean(view.q));
  // The query as it goes in the tab title: no control characters, cut short, and nothing at all when nothing is left.
  const titleQ = $derived.by(() => {
    const t = [...q.replace(/[\p{Cc}\p{Cf}]/gu, '').trim()];
    return t.length > 40 ? `${t.slice(0, 40).join('')}…` : t.join('');
  });
  const filters = $derived(activeOf(view));

  // ---- Results: one numbered page (?page=), read by the load: ROWS whole rows of the columns the grid
  // renders (data.perPage). The grid is measured once it is there; when its columns change (a resize
  // across a breakpoint) the page is asked for again at the new size, at the page holding the emote that
  // was first.
  const pageNo = $derived(view.page);
  /** The columns the grid makes now (null until measured), and whether that is more than a page can fill. */
  let rendered = $state<number | null>(null);
  // The first page, loaded for more columns than the grid makes (the server's guess, a wider window before), is cut to
  // whole rows here instead of being asked for again.
  const loadedPerPage = $derived(data.perPage);
  const perPage = $derived(rendered == null ? loadedPerPage : shownPerPage(pageNo, loadedPerPage, perPageFor(rendered)));
  const loaded = $derived(perPage < loadedPerPage ? data.items.slice(0, perPage) : data.items);
  const totalPages = $derived(Math.min(MAX_PAGES, pageCount(data.total, perPage)));
  let results = $state<HTMLElement>();
  $effect(() => {
    const el = results;
    if (!el) return;
    const measure = () => {
      const w = el.clientWidth;
      if (!w) return;
      const tile = Number.parseFloat(getComputedStyle(document.documentElement).getPropertyValue('--emote-tile')) || undefined;
      const { min, gap } = tileSpec(window.innerWidth, tile);
      rendered = columnsFor(w, min, gap);
    };
    measure();
    const ro = new ResizeObserver(measure);
    ro.observe(el);
    return () => ro.disconnect();
  });
  const wantPerPage = $derived(rendered == null ? loadedPerPage : perPageFor(rendered));
  // Debounced, and not while a request is in flight: the last size wins once it has landed.
  $effect(() => {
    if (rendered != null) {
      const c = Math.min(rendered, MAX_COLUMNS);
      gridColumns.set(c);
      // Remembered for the next visit: the server then renders this exact page and the browser asks for nothing more.
      try {
        if (readCols(document.cookie) !== c) document.cookie = colsCookie(c, location.protocol === 'https:');
      } catch {
        /* cookies off: the page works without */
      }
    }
    const want = wantPerPage;
    if (want === loadedPerPage || switching || perPage === want) return;
    const t = setTimeout(() => {
      const first = (untrack(() => pageNo) - 1) * untrack(() => loadedPerPage);
      void goto(`/search${toSearch({ ...untrack(() => here), page: pageHolding(first, want) })}`, { replaceState: true, keepFocus: true, noScroll: true, invalidate: ['app:search'] });
    }, 200);
    return () => clearTimeout(t);
  });
  // What you hid for yourself ("Hide for me") drops out here; the API answers the same for everyone.
  $effect(() => personal.ensure());
  const shown = $derived(personal.visible(loaded));
  const switching = $derived(!!navigating.to || !!data.late);
  const trending = $derived(view.sort === 'trending');

  const sorts = $derived<{ value: Sort; label: string; icon: IconName }[]>([
    ...(view.q ? [{ value: 'relevance' as const, label: 'Relevance', icon: 'search' as const }] : []),
    { value: 'top', label: 'Top', icon: 'arrow-up' },
    { value: 'trending', label: 'Trending', icon: 'trending' },
    { value: 'new', label: 'New', icon: 'sparkles' },
  ]);
  const windowLabel = $derived(WINDOWS.find((w) => w.value === view.window)?.label.toLowerCase() ?? '');

  // ---- Random emote: any public emote, whatever the filters (see random.ts).
  let rolling = $state(false);
  async function roll() {
    if (rolling) return;
    rolling = true;
    try {
      const whole = { ...here, ...CLEARED, q: '', sort: 'top' as const, page: 1 };
      const id = await randomEmoteId(async (p, n) => (await gql(SEARCH, apiVars(whole, p, n))).searchEmotes);
      if (id) await goto(`/emotes/${id}`);
    } catch {
      /* the button stays: try again */
    } finally {
      rolling = false;
    }
  }

  // ---- Search field: the URL follows the typing (replaced, not pushed, after a short pause).
  let text = $state(untrack(() => data.view.q));
  let input = $state<HTMLInputElement>();
  let timer: ReturnType<typeof setTimeout> | undefined;

  $effect(() => {
    const q = view.q;
    if (document.activeElement !== input) text = q;
  });

  // Select mode is in the URL too, set without a reload.
  let selecting = $state(untrack(() => data.view.select));
  // Follows the address (which `sync` and every navigation keep in step with it).
  $effect.pre(() => {
    selecting = parse(page.url.searchParams).select;
  });
  const here = $derived<Browse>({ ...view, select: selecting });

  function go(over: Partial<Browse>, replace = false) {
    const next = change(here, over);
    return goto(`/search${toSearch(next)}`, { replaceState: replace, keepFocus: true, noScroll: true });
  }
  let clearAll = $state<HTMLButtonElement>();
  let chipsEl = $state<HTMLElement>();
  let gridTop = $state<HTMLElement>();
  // Removing a chip would drop focus to the page: hand it to the next chip's remove button,
  // else Clear all, else the toolbar.
  async function removeChip(key: Active['key'], i: number) {
    await go(without(here, key));
    await tick();
    const rm = chipsEl?.querySelectorAll<HTMLElement>('.chips [role=listitem] button');
    const target = rm?.[Math.min(i, rm.length - 1)] ?? clearAll ?? gridTop?.querySelector<HTMLElement>('[aria-checked="true"]');
    target?.focus();
  }
  function typed() {
    clearTimeout(timer);
    timer = setTimeout(() => {
      if (text.trim() !== view.q) go({ q: text.trim() }, true);
    }, 280);
  }
  function submit(e: SubmitEvent) {
    e.preventDefault();
    clearTimeout(timer);
    if (text.trim() !== view.q) go({ q: text.trim() }, true);
  }
  function clearText() {
    text = '';
    clearTimeout(timer);
    go({ q: '' }, true);
    input?.focus();
  }

  /** Puts the local view state into the address without loading anything again. */
  function sync(at = pageNo) {
    replaceState(`/search${toSearch({ ...here, page: at })}`, page.state);
  }

  // ---- Multi-select (up to CAP): picked ids in the order picked, kept while filters change.
  let sel = $state.raw<Selection>(EMPTY);
  const order = $derived(shown.map((e) => e.id));
  let note = $state('');
  let noteTimer: ReturnType<typeof setTimeout> | undefined;
  function step(s: Step) {
    if (s.sel !== sel && !s.refused) note = ''; // the cap note goes once the picks change again
    sel = s.sel;
    if (s.refused) {
      note = `You can select up to ${CAP} emotes at a time. Add these first, then select more.`;
      clearTimeout(noteTimer);
      noteTimer = setTimeout(() => (note = ''), 4000);
    }
  }
  function setSelecting(on: boolean, id?: string) {
    selecting = on;
    if (!on) sel = EMPTY;
    else if (id && !sel.ids.includes(id)) step(toggle(sel, id));
    sync(pageNo); // leaving Select mode leaves the address without ?select= (the page stays)
  }
  function unpick(done: string[]) {
    note = '';
    sel = { ...sel, ids: sel.ids.filter((id) => !done.includes(id)) };
    return sel.ids;
  }
  // Escape clears the picks (and leaves Select mode when nothing is picked); Ctrl/⌘+A picks what
  // is shown, up to the cap. Not while typing, or inside a menu, popover or sheet.
  function onkeydown(e: KeyboardEvent) {
    if (!selecting || e.defaultPrevented) return;
    const t = e.target as HTMLElement;
    if (t.closest('input, textarea, select, [contenteditable="true"], [role="menu"], [role="dialog"]')) return;
    if (e.key === 'Escape') {
      e.preventDefault();
      note = '';
      if (sel.ids.length) sel = EMPTY;
      else setSelecting(false);
    } else if ((e.ctrlKey || e.metaKey) && !e.altKey && e.key.toLowerCase() === 'a') {
      e.preventDefault();
      step(all(sel, order));
    }
  }
  const signin = $derived(`/signin?back=${encodeURIComponent(page.url.pathname + page.url.search)}`);

  // ---- The workspace: signed in (or, before the session is known, signed in last time).
  const signed = $derived(!!session.me && !session.ended);
  $effect(() => {
    if (signed) sets.ensure();
  });
  let railSheet = $state(false);
  // The tray folds to a strip; remembered on this device (app.html reads it before first paint).
  let trayOpen = $state(true);
  $effect(() => {
    try {
      trayOpen = localStorage.getItem('cyex.browse.tray') !== '0';
    } catch {
      trayOpen = true;
    }
  });
  function toggleTray() {
    trayOpen = !trayOpen;
    document.documentElement.dataset.tray = trayOpen ? '' : 'shut';
    if (trayOpen) delete document.documentElement.dataset.tray;
    try {
      localStorage.setItem('cyex.browse.tray', trayOpen ? '1' : '0');
    } catch {
      /* not remembered */
    }
  }

  // ---- Numbered pages: a page change is a navigation (pushed, so Back returns to the page before),
  // and the grid's top comes into view; focus goes to the grid so keyboard users carry on there.
  const pageHref = (n: number) => `/search${toSearch({ ...here, page: n })}`;
  async function toPage(n: number) {
    await goto(pageHref(n), { keepFocus: true, noScroll: true });
    await tick();
    gridTop?.scrollIntoView({ block: 'start', behavior: 'instant' });
    document.querySelector<HTMLElement>('.results .tile')?.focus({ preventScroll: true });
  }

  // ---- Back navigation brings the scroll position back (the URL already holds the page count).
  export const snapshot = {
    capture: () => ({ y: scrollY }),
    restore: (s: { y: number }) => requestAnimationFrame(() => scrollTo({ top: s.y, behavior: 'instant' })),
  };

  const countText = $derived(`${count(data.total)} ${data.total === 1 ? 'emote' : 'emotes'}`);
  const emptyTitle = $derived(
    q ? `No emotes match “${iso(q)}”.` : trending ? `Nothing trending in the ${windowLabel}.` : 'No emotes yet.',
  );
</script>

<svelte:head>
  <title>{titleQ ? `${titleQ} - ` : ''}Emotes - cyex.tv</title>
  <meta name="description" content="Search approved cyex.tv emotes by name and tag." />
</svelte:head>

{#snippet field()}
  <SearchField bind:value={text} bind:input label="Emote name or tag" placeholder="Search by name or tag…" oninput={typed} onsubmit={submit} onclear={clearText} />
{/snippet}

<svelte:window {onkeydown} />

<div class="wrap ws" class:signed class:shut={!trayOpen}>
  <aside class="rail-col" aria-label="Your sets">
    {#if signed}<SetRail />{:else if !session.known}<div class="hold" aria-hidden="true"><span class="ui-skeleton"></span><span class="ui-skeleton"></span><span class="ui-skeleton"></span></div>{/if}
  </aside>
  <div class="browse">
    <div class="head">
      <div class="title">
        <h1>Emotes</h1>
        {#if !data.error}<p class="total" aria-live="polite">{countText}</p>{/if}
      </div>
      {#if session.known && !signed}
        <p class="invite"><a href={signin}>Sign in</a> to add emotes to your channel.</p>
      {:else if !session.known}
        <!-- Not known yet: the line's place (hidden, and gone when signed in last time), so the head doesn't grow when the session lands. -->
        <p class="invite invite-hold" aria-hidden="true">Sign in to add emotes to your channel.</p>
      {/if}
    </div>

    <div class="toolbar" bind:this={gridTop}>
      <div class="sorts">
        <Segmented label="Sort" size="s" compact options={sorts} value={view.sort} onchange={(v) => go({ sort: v }, true)} />
        {#if trending}
          <span class="vr" aria-hidden="true"></span>
          <WindowMenu value={view.window} onchange={(v) => go({ window: v }, true)} />
        {/if}
      </div>
      <div class="find">{@render field()}</div>
      <div class="acts">
        <IconButton icon="shuffle" label="Random emote" size="s" variant="outline" disabled={rolling} onclick={roll} type="button" />
        <Popover label="Filters" sheet align="end" width="340px">
          {#snippet trigger(props)}
            <button class="btn btn-s filt" type="button" {...props}>
              <Icon name="sliders" size={15} />Filters{#if filters.length}<span class="n">{filters.length}</span>{/if}
            </button>
          {/snippet}
          <BrowseFilters {view} failed={!!data.error} onchange={(o) => go(o)} />
          {#snippet footer()}
            <button class="btn btn-s" type="button" disabled={!filters.length} onclick={() => go({ ...CLEARED })}>Reset</button>
          {/snippet}
        </Popover>
        <label class="switch" class:on={selecting}>
          <span>Select</span>
          <input type="checkbox" role="switch" checked={selecting} onchange={(e) => setSelecting(e.currentTarget.checked)} />
          <span class="track" aria-hidden="true"></span>
        </label>
        {#if signed}
          <button class="btn btn-s tgt" type="button" aria-haspopup="dialog" aria-expanded={railSheet} onclick={() => (railSheet = true)}>
            <Icon name="folder" size={15} /><span class="tw">Adding to</span>
            <bdi>{sets.current ? setLabel(sets.current) : sets.sets ? 'No set' : 'Your set'}</bdi>
            <Icon name="chevron-down" size={14} />
          </button>
        {:else if !session.known}
          <!-- Signed in last time (the first-paint hint): the button's place, so the toolbar doesn't wrap later. -->
          <span class="btn btn-s tgt tgt-hold" aria-hidden="true"><Icon name="folder" size={15} /><span class="tw">Adding to</span><bdi>Your set</bdi><Icon name="chevron-down" size={14} /></span>
        {/if}
      </div>
    </div>

    {#if trending}
      <p class="wlabel">Ranked by how many channels added them in the {windowLabel}.</p>
    {/if}

    {#if filters.length}
      <div class="chips" bind:this={chipsEl} role="list" aria-label="Active filters">
        {#each filters as f, i (f.key)}
          <span role="listitem"><Chip label={f.label} onremove={() => removeChip(f.key, i)} /></span>
        {/each}
        <button class="link clearall" type="button" bind:this={clearAll} onclick={() => go({ ...CLEARED })}>Clear all</button>
      </div>
    {/if}

    {#if data.error}
      <div class="state">
        <Problem cause="server" onretry={() => invalidate('app:search')} />
      </div>
    {:else if shown.length === 0 && pageNo === 1 && !switching}
      <div class="state">
        <State title={emptyTitle}>
          {#if filters.length}
            {filters.map((f) => f.label).join(', ')} {filters.length === 1 ? 'is' : 'are'} on. Removing {filters.length === 1 ? 'it' : 'one'} may bring emotes back.
          {:else if view.q}
            Check the spelling, try a shorter name or a tag.
          {:else if trending}
            Quiet in here. Try a longer time range.
          {:else}
            Approved emotes will appear here.
          {/if}
          {#snippet actions()}
            {#if trending && !filters.length && !view.q && view.window !== 'month'}
              <button class="btn btn-s" type="button" onclick={() => go({ window: 'month' }, true)}>Show last 30 days</button>
            {:else if filters.length}
              <button class="btn btn-s" type="button" onclick={() => go({ ...CLEARED })}>Clear filters</button>
            {:else if view.q}
              <button class="btn btn-s" type="button" onclick={clearText}>Clear search</button>
            {/if}
          {/snippet}
        </State>
      </div>
    {:else}
      <div class="results" class:dim={switching} class:clip={rendered == null} bind:this={results}>
        <BrowseGrid
          items={shown}
          eager={12}
          loading={switching && shown.length === 0}
          skeletons={wantPerPage}
          columns={rendered != null && rendered > MAX_COLUMNS ? MAX_COLUMNS : undefined}
          label={trending ? `Trending emotes, ${windowLabel}` : 'Emotes'}
          ranked={trending}
          {selecting}
          {sel}
          onstep={step}
          onstart={(id) => setSelecting(true, id)}
          onstop={() => setSelecting(false)}
        />
      </div>
      <div class="more">
        <Pagination page={pageNo} last={totalPages} href={pageHref} onpage={toPage} busy={switching} total={data.total} {perPage} label="Emote pages" />
      </div>
    {/if}
    {#if selecting && !data.error}
      <SelectBar
        items={shown}
        ids={sel.ids}
        shown={shown.length}
        {signin}
        {note}
        onall={() => step(all(sel, order))}
        onclear={() => ((sel = EMPTY), (note = ''))}
        onexit={() => setSelecting(false)}
        onadded={unpick}
      />
    {/if}
  </div>
  <aside class="tray-col" aria-label={sets.current ? `Emotes in ${setLabel(sets.current)}` : 'Your set'}>
    {#if signed}<TargetTray open={trayOpen} ontoggle={toggleTray} />{/if}
  </aside>
</div>

{#if signed}
  <BottomSheet bind:open={railSheet} label="Choose a set to add to">
    {#if railSheet}<SetRail sheet onpicked={() => (railSheet = false)} />{/if}
  </BottomSheet>
{/if}

<style>
  /* The workspace: the rail, the grid, the tray. Signed out (no hint either) only the grid. The
     columns are decided by CSS (and the first-paint hint), so nothing moves when the session lands. */
  .ws { display: grid; grid-template-columns: minmax(0, 1fr); column-gap: 24px; align-items: start; }
  .rail-col, .tray-col { background: var(--bg); display: none; }
  .browse { min-width: 0; padding-top: var(--rail-gap); padding-bottom: 32px; }
  @media (min-width: 900px) {
    :global(html[data-signed]) .ws, .ws.signed { grid-template-columns: 248px minmax(0, 1fr); }
    :global(html[data-signed]) .rail-col, .signed .rail-col { display: block; position: sticky; top: var(--top-h); height: calc(100svh - var(--top-h));
      overflow-y: auto; overscroll-behavior: contain; margin-left: calc(-1 * var(--page-pad)); padding: var(--rail-gap) 12px 24px var(--page-pad);
      border-right: 1px solid var(--border); }
    .tgt { display: none; }
  }
  @media (min-width: 1100px) {
    :global(html[data-signed]) .ws, .ws.signed { grid-template-columns: 248px minmax(0, 1fr) var(--aside-w); }
    :global(html[data-signed][data-tray='shut']) .ws, .ws.signed.shut { grid-template-columns: 248px minmax(0, 1fr) 44px; }
    :global(html[data-signed]) .tray-col, .signed .tray-col { display: block; position: sticky; top: var(--top-h); height: calc(100svh - var(--top-h));
      overflow-y: auto; overscroll-behavior: contain; margin-right: calc(-1 * var(--page-pad)); border-left: 1px solid var(--border); background: var(--surface);
      }
  }
  /* Signed out after all (the hint was stale): back to one column. */
  .ws:not(.signed) .rail-col:empty, .ws:not(.signed) .tray-col:empty { display: none; }
  .hold { display: grid; gap: 8px; }
  .hold span { display: block; height: var(--ctl-h); border-radius: var(--radius-btn); }
  .invite { margin: 0; font-size: var(--t-small); color: var(--muted); }
  .invite a { color: var(--accent-text); font-weight: 600; }
  .invite-hold { visibility: hidden; pointer-events: none; }
  :global(html[data-signed]) .invite-hold { display: none; }
  .tgt { height: var(--tb-h); max-width: 260px; min-width: 0; }
  .tgt bdi { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-weight: 700; }
  .tgt .tw { color: var(--muted); font-weight: 500; }
  .tgt :global(svg) { flex: none; color: var(--dim); }
  .tgt-hold { visibility: hidden; pointer-events: none; }
  :global(html:not([data-signed])) .tgt-hold { display: none; }

  /* Title row: the one page title and the count. */
  .head { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 12px 16px; min-height: 40px; }
  .title { display: flex; align-items: baseline; gap: 10px; min-width: 0; }
  h1 { margin: 0; font-size: var(--t-page); line-height: 1.25; letter-spacing: -.02em; }
  .total { margin: 0; font-size: var(--t-nav); color: var(--muted); font-variant-numeric: tabular-nums; white-space: nowrap; }

  /* Toolbar: sort (and Trending's window), the search field, then Filters, Select and the target set. */
  /* One control height in the bar: the field, Filters and the target button are --tb-h tall. */
  .title, .wlabel, .more { background: var(--bg); }
  .toolbar { background: var(--surface); padding: 9px 12px; border: 1px solid var(--border); border-radius: var(--radius-card);
    --tb-h: var(--ctl-s, 32px); display: flex; flex-wrap: wrap; align-items: center; gap: 10px 12px; margin-top: 16px; }
  .sorts { display: flex; flex-wrap: wrap; align-items: center; gap: 8px; min-width: 0; }
  /* Wide enough for its placeholder: with both rails open the buttons wrap under it instead. */
  .find { flex: 1 1 220px; min-width: 220px; max-width: 420px; }
  .find :global(.search input) { height: var(--tb-h); }
  /* Touch: inputs are 44px tall (app.css), so the buttons beside the field are too. */
  :global(html[data-input='touch']) .toolbar { --tb-h: 44px; }
  .vr { width: 1px; height: 18px; margin: 0 4px; background: var(--border-strong); }
  .acts { display: flex; flex-wrap: wrap; align-items: center; gap: 8px 12px; margin-left: auto; min-width: 0; }
  .filt { height: var(--tb-h); }
  .filt :global(svg) { color: var(--dim); }
  .n { display: inline-grid; place-items: center; min-width: 18px; height: 18px; padding: 0 5px; border-radius: var(--radius-pill);
    background: var(--accent-dim); color: var(--accent-text); font-size: 12px; font-weight: 600; font-variant-numeric: tabular-nums; }

  /* Select: the cyex-app switch. Accent track when on, with a tick on it so on reads as on. */
  .switch { position: relative; display: inline-flex; align-items: center; gap: 8px; min-height: var(--ctl-h); padding: 0 2px;
    font-size: var(--t-nav); font-weight: 500; color: var(--muted); cursor: pointer; user-select: none; }
  .switch.on { color: var(--text); font-weight: 700; }
  .switch input { position: absolute; inset: 0; width: 100%; height: 100%; margin: 0; opacity: 0; cursor: pointer; }
  .track { position: relative; width: 36px; height: 20px; border-radius: var(--radius-pill); background: var(--border-strong);
    box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--text) 40%, transparent); transition: background-color var(--fast) var(--ease); }
  .track::before { content: ''; position: absolute; top: 3px; left: 3px; width: 14px; height: 14px; border-radius: 50%; background: var(--text);
    transition: translate var(--fast) var(--ease), background-color var(--fast); }
  .track::after { content: ''; position: absolute; top: 6px; left: 9px; width: 2px; height: 8px; border-radius: 1px; background: var(--primary-ink); opacity: 0; }
  .on .track { background: var(--primary); box-shadow: none; }
  .on .track::before { translate: 16px 0; background: var(--primary-ink); }
  .on .track::after { opacity: 1; }
  .switch:has(input:focus-visible) .track { outline: 2px solid var(--focus-ring); outline-offset: 2px; }

  .wlabel { margin: 8px 0 0; font-size: var(--t-small); color: var(--muted); }
  .chips { display: flex; flex-wrap: wrap; align-items: center; gap: 8px; margin-top: 12px; }
  .clearall { background: none; border: 0; padding: 0 8px; font: inherit; font-size: var(--t-small); cursor: pointer; min-height: 40px; margin-block: 0; }

  .results { margin-top: 16px; transition: opacity var(--fast) ease-out; }
  .results.dim { opacity: .55; transition-delay: .15s; }
  /* Until the grid is measured (server render, then hydration) it is cut to the page's 15 rows, so a phone's two columns of a
     120-tile page don't push the footer 60 rows down and then jump back. A row is the tile's height (EmoteTile: 163.7px) and the grid's gap. */
  :global(html.js) .results.clip { --row-gap: 16px; overflow: clip; max-height: calc(15 * 163.7px + 14 * var(--row-gap)); }
  @media (max-width: 639.98px) { :global(html.js) .results.clip { --row-gap: 8px; } }
  .more { padding: 32px 0 8px; }
  .state { margin-top: 16px; }

  /* Narrow: the field takes its own row first, the rest wraps under it. */
  @media (max-width: 719.98px) {
    .find { order: -1; flex-basis: 100%; max-width: none; }
    .acts { margin-left: 0; }
  }
  @media (max-width: 479.98px) { .title { flex-direction: column; align-items: flex-start; gap: 0; } }
  @media (prefers-reduced-motion: reduce) { :global(html:not([data-motion='full'])) .results, :global(html:not([data-motion='full'])) .track, :global(html:not([data-motion='full'])) .track::before { transition: none; } }
</style>
