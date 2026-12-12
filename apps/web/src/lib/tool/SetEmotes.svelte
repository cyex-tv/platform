<script lang="ts">
  import Dialog from '$lib/components/Dialog.svelte';
  // The emotes of a set, a page at a time (a set can hold a thousand): the first 120, Load more
  // for the next, and Filter asks the API, so it looks through the whole set and not just what
  // is drawn. Rename and remove are on every tile for the pointer; from the keyboard the grid is one tab
  // stop (arrows move by its real columns, Home and End jump, Enter opens the emote), the
  // context-menu key, Shift+F10 or the ⋯ on the focused tile open Rename and Remove, and Delete
  // asks to remove. One emote can be in a set several times under different names (aliases):
  // each name is a slot of its own here, renamed and removed on its own.
  import { onDestroy, tick, untrack } from 'svelte';
  import Capacity from '$lib/components/Capacity.svelte';
  import Icon from '$lib/components/Icon.svelte';
  import Meter from '$lib/components/Meter.svelte';
  import { ApiError, gql } from '$lib/api';
  import type { SetEmotesQuery } from '$lib/gql/graphql';
  import { ADD_SET_EMOTE, REMOVE_SET_EMOTE, SET_EMOTES, UPDATE_SET_EMOTE } from '$lib/queries';
  import { liveNameProblem } from '$lib/name-rules.svelte';
  import { slotProblem } from '$lib/sets/add-as.svelte';
  import EmoteGrid from '$lib/components/EmoteGrid.svelte';
  import LoadMore from '$lib/components/LoadMore.svelte';
  import type { CardEmote } from '$lib/components/EmoteTile.svelte';
  import { clean, iso } from '$lib/format';
  import State from '$lib/components/State.svelte';
  import Confirm from './Confirm.svelte';
  import { clampIndex, columnsFrom, isNavKey, nextIndex } from './grid-nav';
  import SetEmoteMenu from './SetEmoteMenu.svelte';
  import { session } from './session.svelte';
  import { STATE_LABEL } from './state';
  import { fail, notify } from './notices.svelte';
  import SetSort from '$lib/sets/SetSort.svelte';
  import { sortMembers, sortWhenLoaded, type SetSort as Sort } from '$lib/sets/sort';
  import { SET_PAGE, appendPage, pagesAfter, pagesFor, type MemberChange } from './set-paging';

  type Member = SetEmotesQuery['setEmotes']['items'][number];
  type Props = {
    setId: string;
    capacity: number;
    used: number;
    /** Bumped when emotes were added from outside: the pages are read again. */
    rev?: number;
    /** The set changed here; `change` says how, so the page can follow without reading it all again. */
    onchange: (change?: MemberChange) => unknown;
    /** A personal set: members not approved for personal use are flagged (ADR 0039; they stay). */
    personal?: boolean;
  };
  let { setId, capacity, used, rev = 0, onchange, personal = false }: Props = $props();
  let gridEl = $state<HTMLElement>();
  let heading = $state<HTMLElement>();
  /** Slots (by name) with a remove on its way: one request per row, however often it is pressed. */
  let removing = $state(new Set<string>());

  let items = $state<Member[]>([]);
  /** The last page read, and how many emotes were removed since (they shift the pages after them up). */
  let pageNo = 1;
  let removedSince = 0;
  let total = $state(0);
  /** The first page is on its way (or the filter changed). */
  let loading = $state(true);
  let more = $state(false);
  let problem = $state('');
  let moreProblem = $state('');
  let filter = $state('');
  /** What the list was read with: the filter, a moment after typing stops. */
  let asked = $state('');
  /** The slot being renamed, by its name in the set. */
  let editing = $state<string | null>(null);
  let alias = $state('');
  let zeroWidth = $state(false);
  /** The rename is on its way: a second press sends nothing. */
  let saving = $state(false);
  /** Why the rename failed, in the dialog (a toast would sit behind it). */
  let failure = $state('');
  let dialog: Dialog;
  // The name as it was is fine (a switched-off script blocks new names only).
  const aliasError = $derived(editing !== null && alias.trim() === editing ? null : liveNameProblem(alias));

  let token = 0;
  let timer: ReturnType<typeof setTimeout> | undefined;
  onDestroy(() => clearTimeout(timer));

  /** Reads the list from the first page: one page, or as many as are on screen when `keep`. */
  async function read(keep: boolean) {
    const mine = ++token;
    more = false; // a page of the old list no longer holds the button
    moreProblem = '';
    const pages = keep ? pagesFor(items.length) : 1;
    problem = '';
    if (!keep) loading = true;
    try {
      const got = await Promise.all(
        Array.from({ length: pages }, (_, i) => gql(SET_EMOTES, { id: setId, query: asked || null, page: i + 1, perPage: SET_PAGE })),
      );
      if (mine !== token) return;
      items = got.flatMap((r) => r.setEmotes.items);
      pageNo = pages;
      removedSince = 0;
      total = got[0].setEmotes.total;
    } catch (err) {
      if (mine !== token) return;
      problem = err instanceof ApiError && err.code === 'rate_limited' ? err.message : 'Check your connection and try again.';
    } finally {
      if (mine === token) loading = false;
    }
  }

  async function loadMore() {
    if (more) return;
    const mine = token;
    more = true;
    moreProblem = '';
    try {
      const asking = pagesAfter(pageNo, removedSince);
      const got = await Promise.all(asking.map((n) => gql(SET_EMOTES, { id: setId, query: asked || null, page: n, perPage: SET_PAGE })));
      if (mine !== token) return;
      for (const r of got) items = appendPage(items, r.setEmotes.items);
      total = got[got.length - 1].setEmotes.total;
      pageNo += 1;
      removedSince = 0;
    } catch {
      if (mine !== token) return;
      moreProblem = 'Couldn’t load more.';
    } finally {
      if (mine === token) more = false;
    }
  }

  // The filter asks the API a moment after typing stops.
  $effect(() => {
    const q = filter.trim();
    untrack(() => {
      clearTimeout(timer);
      if (q === asked) return;
      timer = setTimeout(() => {
        asked = q;
        void read(false);
      }, 250);
    });
  });
  // The first read, and a read again when emotes were added elsewhere (the pages on screen stay).
  let seen = -1;
  $effect(() => {
    void setId;
    const r = rev;
    untrack(() => {
      if (seen === r) return;
      const again = seen !== -1;
      seen = r;
      void read(again);
    });
  });

  const byId = $derived(new Map(items.map((m) => [m.emote.id, m])));
  /** Every slot by its name in the set. */
  const byName = $derived(new Map(items.map((m) => [m.name, m])));
  /** The slot a tile shows: its set name is `shownName` when it differs from the emote's. */
  const slotOf = (e: CardEmote) => byName.get(e.shownName ?? e.name);
  const aliasChanged = $derived.by(() => {
    const m = byName.get(editing ?? '');
    return !!m && (alias !== m.name || zeroWidth !== m.zeroWidth);
  });
  const aliasFor = $derived(clean(byName.get(editing ?? '')?.emote.name ?? ''));
  // View only: the sort changes the order drawn here, never what is saved. It waits until every
  // emote is loaded: sorting part of the set would put the wrong ones first.
  let sortBy = $state<Sort>('default');
  const shownSort = $derived(sortWhenLoaded(sortBy, items.length, total));
  const allLoaded = $derived(items.length >= total);
  /** An emote as this set shows it: its set name when renamed, zero-width as set here. */
  const tiles = $derived<CardEmote[]>(
    sortMembers(items, shownSort).map((m) => ({ ...m.emote, shownName: m.name !== m.emote.name ? m.name : undefined, flags: { ...m.emote.flags, zeroWidth: m.zeroWidth } })),
  );

  function edit(m: Member) {
    editing = m.name;
    alias = m.name;
    zeroWidth = m.zeroWidth;
    failure = '';
    dialog.open();
  }

  async function save(e: SubmitEvent) {
    e.preventDefault();
    if (!editing || aliasError || saving) return;
    saving = true;
    failure = '';
    const from = editing;
    const slot = byName.get(from);
    if (!slot) return;
    const to = alias.trim();
    try {
      await gql(UPDATE_SET_EMOTE, { setId, emoteId: slot.emote.id, name: from, input: { name: to, zeroWidth } });
      items = items.map((m) => (m.name === from ? { ...m, name: to, zeroWidth } : m));
      dialog.close();
      notify('Saved.');
      void onchange({ kind: 'rename', id: slot.emote.id, from, to });
    } catch (err) {
      failure = err instanceof ApiError && err.code !== 'bad_name' && err.code !== 'name_script_off' ? slotProblem(err, iso(to)) : err instanceof ApiError && err.message ? err.message : 'Couldn’t save. Try again.';
    } finally {
      saving = false;
    }
  }

  // ---- Keyboard: one tab stop for the whole grid (roving), arrows by the real columns.
  let active = $state(0);
  let menu = $state<{ id: string; x: number; y: number } | null>(null);
  /** The emote whose remove is being asked, and where the ask is anchored. */
  let asking = $state<{ id: string; x: number; y: number } | null>(null);
  let anchor = $state<HTMLButtonElement>();
  const tileEls = () => [...(gridEl?.querySelectorAll<HTMLElement>('ul.grid > li > .tile') ?? [])];
  const indexOf = (el: Element | null) => tileEls().indexOf(el?.closest<HTMLElement>('.tile') as HTMLElement);

  // The one tab stop: the active tile; the rest (and the buttons under them) are reached with the arrows and the menu.
  $effect(() => {
    void tiles;
    const at = active;
    void tick().then(() => {
      const els = tileEls();
      const keep = clampIndex(at, els.length);
      els.forEach((el, i) => el.setAttribute('tabindex', i === keep ? '0' : '-1'));
    });
  });

  function focusTile(i: number) {
    const els = tileEls();
    const n = clampIndex(i, els.length);
    active = n;
    els.forEach((el, k) => el.setAttribute('tabindex', k === n ? '0' : '-1'));
    els[n]?.focus({ preventScroll: true });
    els[n]?.scrollIntoView({ block: 'nearest', behavior: 'instant' });
  }

  function onfocusin(e: FocusEvent) {
    const i = indexOf(e.target as Element);
    if (i >= 0) active = i;
  }

  function memberAt(i: number) {
    const t = tiles[i];
    return t ? slotOf(t) : undefined;
  }
  /** Where a slot's tile is in the grid. */
  const tileIndex = (name: string) => tiles.findIndex((t) => (t.shownName ?? t.name) === name);

  function openMenu(i: number) {
    const el = tileEls()[i];
    const m = memberAt(i);
    if (!el || !m) return;
    const r = el.getBoundingClientRect();
    menu = { id: m.name, x: r.right - 8 - 160, y: r.top + 38 };
  }
  function closeMenu(refocus: boolean) {
    menu = null;
    if (refocus) tileEls()[active]?.focus();
  }

  function askRemove(i: number) {
    const el = tileEls()[i];
    const m = memberAt(i);
    if (!el || !m || removing.has(m.name)) return;
    const r = el.getBoundingClientRect();
    asking = { id: m.name, x: r.left + r.width / 2, y: r.bottom - 6 };
    void tick().then(() => anchor?.click());
  }

  function onkeydown(e: KeyboardEvent) {
    const i = indexOf(e.target as Element);
    if (i < 0 || e.altKey || e.ctrlKey || e.metaKey) return;
    if (isNavKey(e.key) && !e.shiftKey) {
      const els = tileEls();
      const to = nextIndex(e.key, i, els.length, columnsFrom(els.map((el) => el.getBoundingClientRect().top)));
      e.preventDefault();
      if (to >= 0) focusTile(to);
    } else if (e.key === 'ContextMenu' || (e.key === 'F10' && e.shiftKey)) {
      e.preventDefault();
      openMenu(i);
    } else if (e.key === 'Delete') {
      e.preventDefault();
      askRemove(i);
    }
  }
  // The context-menu key also raises a contextmenu event with no pointer: the page's own menu replaces the browser's.
  function oncontextmenu(e: MouseEvent) {
    if (e.clientX === 0 && e.clientY === 0 && indexOf(e.target as Element) >= 0) e.preventDefault();
  }

  let settleUntil = 0;
  async function undoRemove(m: Member) {
    try {
      await gql(ADD_SET_EMOTE, { setId, emoteId: m.emote.id, input: { name: m.name, zeroWidth: m.zeroWidth } });
      await onchange({ kind: 'add', id: m.emote.id, name: m.name });
      await read(true);
    } catch (err) {
      fail(err);
    }
  }

  async function remove(m: Member, viaKeyboard = false) {
    const id = m.emote.id;
    const name = m.name;
    // One remove at a time, and a beat after it: the grid closes the gap under the pointer, so a
    // double-click would otherwise remove the emote that slid into place.
    if (removing.size || Date.now() < settleUntil) return;
    removing = new Set([...removing, name]);
    // Focus goes to the row that takes this one's place (the next, or the last), not the page.
    const at = tileIndex(name);
    try {
      await gql(REMOVE_SET_EMOTE, { setId, emoteId: id, name });
      notify(`${iso(name)} removed.`, false, { ms: 6000, action: { label: 'Undo', run: () => void undoRemove(m) } });
      items = items.filter((x) => x.name !== name);
      total = Math.max(0, total - 1);
      removedSince += 1;
      await onchange({ kind: 'remove', id, name, stillIn: items.some((x) => x.emote.id === id) });
      await tick();
      if (viaKeyboard) {
        if (tiles.length) focusTile(Math.min(at, tiles.length - 1));
        else heading?.focus();
        return;
      }
      const rows = gridEl?.querySelectorAll<HTMLElement>('.below .danger');
      const next = rows?.length ? rows[Math.min(at, rows.length - 1)] : null;
      (next ?? heading)?.focus();
    } catch (err) {
      fail(err);
    } finally {
      settleUntil = Date.now() + 500;
      const left = new Set(removing);
      left.delete(name);
      removing = left;
    }
  }
</script>

<!-- Flat (redesign round 2): a slim bar (label, filter, mono capacity and its meter) over the
     set's emotes in the same grid as everywhere else; no panel box. -->
<section class="set-emotes">
  <div class="bar-row">
    <h2 class="lbl" bind:this={heading} tabindex="-1">In this set</h2>
    <span class="cap ui-mono"><Capacity {used} {capacity} /></span>
    <span class="mtr"><Meter used={used} capacity={capacity} /></span>
    <SetSort class="ui-input sort" value={shownSort} disabled={!allLoaded} title={allLoaded ? undefined : 'Load every emote to sort them'} onchange={(by) => (sortBy = by)} />
    <label class="find">
      <Icon name="search" size={15} />
      <input class="ui-input filter" type="search" bind:value={filter} placeholder="Filter this set…" aria-label="Filter emotes in this set" />
    </label>
  </div>
  {#if loading && items.length === 0}
    <State bare kind="loading" title="Loading emotes…" />
  {:else if problem}
    <State bare kind="error" title="Couldn’t load emotes">
      {problem}
      {#snippet actions()}<button class="ui-btn secondary small" type="button" onclick={() => read(false)}>Try again</button>{/snippet}
    </State>
  {:else if items.length === 0 && !asked}
    <State bare title="No emotes in this set yet">Search below to add emotes.</State>
  {:else if items.length === 0}
    <State bare title="No matches">No emotes match “{asked}”.</State>
  {:else}
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div class="grid" bind:this={gridEl} {onkeydown} {onfocusin} {oncontextmenu}>
      <EmoteGrid
        items={tiles}
        label="Emotes in this set"
        eager={12}
        href={(e) => (byId.get(e.id)?.emote.owner?.id === session.me?.id ? `/me/emotes/${e.id}` : `/emotes/${e.id}`)}
        note={(e) => {
          const em = byId.get(e.id)?.emote;
          const st = em?.state;
          if (st && st !== 'APPROVED') return STATE_LABEL[st].toLowerCase();
          // Added before personal sets took approved-for-personal-use emotes only: kept, but flagged.
          const pu = em?.approvals?.personalUse;
          if (personal && pu && pu !== 'APPROVED') return pu === 'DENIED' ? 'not for personal use' : 'personal use pending';
          return undefined;
        }}
      >
        {#snippet below(e)}
          {@const m = slotOf(e)}
          {#if m}
            {#if m.name !== m.emote.name}<span class="of" title="Alias of {clean(m.emote.name)}">alias of <bdi>{clean(m.emote.name)}</bdi></span>{/if}
            <button class="more" type="button" tabindex="-1" aria-label="More for {iso(m.name)}" aria-haspopup="menu"
              onclick={(ev) => { const r = ev.currentTarget.getBoundingClientRect(); menu = { id: m.name, x: r.right - 160, y: r.bottom + 4 }; active = Math.max(0, tileIndex(m.name)); }}>
              <Icon name="more" size={16} />
            </button>
            <button class="ui-icon" type="button" tabindex="-1" aria-label="Rename {iso(m.name)}" title="Rename" onclick={() => edit(m)}>
              <svg viewBox="0 0 24 24" width="16" height="16" aria-hidden="true"><path d="M4 20h4L19 9l-4-4L4 16v4ZM14 6l4 4" /></svg>
            </button>
            <button class="ui-icon danger" type="button" tabindex="-1" aria-label="Remove {iso(m.name)}" title="Remove"
              aria-disabled={removing.size ? 'true' : undefined} onclick={() => remove(m)}>
              <svg viewBox="0 0 24 24" width="16" height="16" aria-hidden="true"><path d="M5 7h14M10 11v6M14 11v6M6 7l1 13h10l1-13M9 7V4h6v3" /></svg>
            </button>
          {/if}
        {/snippet}
      </EmoteGrid>
      <div class="foot"><LoadMore hasMore={items.length < total} busy={more} error={moreProblem} {total} onmore={loadMore} /></div>
    </div>
  {/if}
</section>

{#if menu}
  {@const mm = byName.get(menu.id)}
  {#if mm}
    <SetEmoteMenu name={clean(mm.name)} x={menu.x} y={menu.y}
      onrename={() => { closeMenu(false); edit(mm); }}
      onremove={() => { const i = tileIndex(mm.name); closeMenu(true); askRemove(i); }}
      onclose={closeMenu} />
  {/if}
{/if}

<!-- The ask for Delete and the menu's Remove: the usual bubble, anchored under the tile. -->
{#if asking}
  {@const at = asking}
  {@const am = byName.get(at.id)}
  <Confirm label="Remove" confirm="Click again to remove" onconfirm={() => am && remove(am, true)}>
    {#snippet trigger(props)}
      <button bind:this={anchor} class="anchor" type="button" tabindex="-1" aria-label="Remove {am ? iso(am.name) : 'emote'}" {...props}
        style:left="{at.x}px" style:top="{at.y}px" onfocus={() => tileEls()[active]?.focus()}></button>
    {/snippet}
  </Confirm>
{/if}

<Dialog bind:this={dialog} titleId="alias-title" busy={saving} guard={aliasChanged} onsubmit={save}>
  {#snippet heading()}Rename {#if aliasFor}<bdi>{aliasFor}</bdi>{:else}the emote{/if} in this set{/snippet}
  <label class="ui-field">
    <span class="ui-label">Name in this set</span>
    <input class="ui-input" bind:value={alias} maxlength="100" spellcheck="false" aria-invalid={aliasError ? 'true' : undefined} />
    {#if aliasError}<span class="ui-error">{aliasError}</span>{:else if failure}<span class="ui-error" role="alert">{failure}</span>{:else}<span class="ui-hint">Only applies to this set. The emote’s original name{#if aliasFor && aliasFor !== clean(alias.trim())} (<bdi>{aliasFor}</bdi>){/if} won’t change.</span>{/if}
  </label>
  <label class="ui-row">
    <div><strong>Zero-width</strong><span class="ui-hint">Drawn over the emote before it.</span></div>
    <input class="ui-switch" type="checkbox" bind:checked={zeroWidth} />
  </label>
  {#snippet footer()}
    <button class="ui-btn secondary" type="button" onclick={() => dialog.close()}>Cancel</button>
    <button class="ui-btn primary" type="submit" disabled={!!aliasError || saving}>{saving ? 'Saving…' : 'Save'}</button>
  {/snippet}
</Dialog>

<style>
  .bar-row { display: flex; flex-wrap: wrap; align-items: center; gap: 8px 16px; min-height: 52px; padding: 6px 0; margin-bottom: 16px;
    border-bottom: 1px solid var(--border); }
  .lbl { margin: 0; font-size: var(--t-label, 12px); font-weight: 600; letter-spacing: .06em; text-transform: uppercase; color: var(--dim); }
  .lbl:focus { outline: none; }
  .cap { font-size: 12px; color: var(--muted); }
  .mtr { display: block; width: 120px; }
  .bar-row :global(.sort) { height: var(--ctl-h); min-height: var(--ctl-h); width: auto; margin-left: auto; }
  .find { position: relative; display: block; flex: 0 1 260px; min-width: 0; }
  .find :global(svg) { position: absolute; left: 11px; top: 50%; translate: 0 -50%; color: var(--dim); pointer-events: none; }
  .filter { width: 100%; height: var(--ctl-h); min-height: var(--ctl-h); padding-left: 34px; }
  @media (max-width: 639.98px) { .find { flex-basis: 100%; } .bar-row :global(.sort) { margin-left: 0; } }
  .grid :global(.below) { min-height: 36px; flex-wrap: wrap; }
  .of { flex-basis: 100%; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; text-align: center;
    font-size: var(--t-fine); color: var(--dim); }
  .grid :global(li) { position: relative; }
  /* ⋯ on the tile that has keyboard focus: the menu's button, in the tile's top-right corner (the pointer has the buttons under it). */
  .more { position: absolute; top: 6px; right: 6px; z-index: 1; display: none; place-items: center; width: var(--ctl-s); height: var(--ctl-s);
    padding: 0; border: 1px solid var(--border-strong); border-radius: var(--radius); background: var(--surface); color: var(--text); cursor: pointer; }
  .grid :global(li:has(:focus-visible) .more) { display: inline-grid; }
  .more:focus-visible { outline-offset: 0; }
  .anchor { position: fixed; width: 1px; height: 1px; padding: 0; border: 0; opacity: 0; pointer-events: none; }
  .foot { margin-top: 16px; }
  @media (hover: hover) { .danger:hover { color: var(--red); } }
  .danger[aria-disabled='true'] { opacity: .5; cursor: progress; }
  .ui-row .ui-hint { display: block; }
</style>
