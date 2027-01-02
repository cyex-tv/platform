<script lang="ts">
  // The one cyex menu for emote tiles (right-click, the ⋯ button, the context-menu key), for one
  // emote or for the picked ones (right-click a picked tile in Select mode):
  //   Add to / Remove from the target set; "Add to…", a second page listing every set you
  //   can edit, the target set too (grouped like the rail, a filter past 8 sets, each with how full it is); only the
  //   target set gets a quick add/remove row; Open in new tab, Copy link; Hide everything by the
  //   creator (signed in, one emote); Favorite (one emote; signed out, sign-in); Select. On a set's page, "Remove from
  //   this set" when you may take emotes out of it, and "Delete emote" (asked first, in the
  //   confirm bubble) on emotes you may delete (MenuExtras).
  // Placed at the pointer (or under the ⋯), kept 8px inside the window, in the top layer so
  // nothing clips it. ↑ ↓ Home End move; → or Enter opens "Add to…", ← or Escape comes back from
  // it; Escape, a click outside, scrolling or Tab close the menu, and focus goes back to the tile.
  import { tick } from 'svelte';
  import { page } from '$app/state';
  import { copy } from '$lib/clipboard.svelte';
  import { clean, count } from '$lib/format';
  import { onOpener } from '$lib/menu-opener';
  import { pop } from '$lib/motion';
  import { notify } from '$lib/tool/notices.svelte';
  import { session } from '$lib/tool/session.svelte';
  import { setsHref } from '$lib/profile/rows';
  import { listError, personal } from '$lib/personal/lists.svelte';
  import Icon from '../Icon.svelte';
  import type { CardEmote } from '../EmoteTile.svelte';
  import { FILTER_FROM, filterGroups, groupSets } from './set-filter';
  import { target as store, setLabel, slotsOf, used, type SetItem, type TargetSet } from './target.svelte';
  import type { MenuExtras } from './menu-extras.svelte';
  import { gql } from '$lib/api';
  import { DELETE_EMOTE } from '$lib/queries';
  import Confirm from '$lib/tool/Confirm.svelte';
  import { favoriteKey, favorites } from '$lib/favorites/store.svelte';

  type Props = {
    /** The emote right-clicked, or every picked one. */
    emotes: CardEmote[];
    x: number;
    y: number;
    /** Multi-select is on (the Select item is left out then). */
    selecting: boolean;
    /** Select mode; left out where the grid has none (no Select item). */
    onselect?: () => void;
    onclose: (refocus: boolean) => void;
  } & MenuExtras;
  let { emotes, x, y, selecting, onselect, onclose, here, deletable, ondeleted }: Props = $props();

  let el = $state<HTMLDivElement>();
  let left = $state(0);
  let top = $state(0);
  let view = $state<'main' | 'sets'>('main');
  let query = $state('');
  /** Which of the sets hold the emotes couldn't be read. */
  let unmarked = $state(false);

  const one = $derived(emotes.length === 1 ? emotes[0] : null);
  const ids = $derived(emotes.map((e) => e.id));
  const set = $derived(store.current);
  const inTarget = $derived(set ? ids.filter((id) => set.held.has(id)) : []);
  const notInTarget = $derived(set ? ids.filter((id) => !set.held.has(id)) : ids);
  const sets = $derived(store.sets ?? []);
  const groups = $derived(groupSets(sets));
  const filterable = $derived(sets.length > FILTER_FROM);
  const shownGroups = $derived(filterGroups(groups, filterable ? query : ''));
  const label = $derived(one ? clean(one.name) : `${count(emotes.length)} emotes`);
  const link = (id: string) => `${page.url.origin}/emotes/${id}`;
  const signin = $derived(`/signin?back=${encodeURIComponent(page.url.pathname + page.url.search)}`);

  $effect(() => {
    store.ensure();
    personal.ensure();
    favorites.ensure();
  });

  const favorite = $derived(!!one && favorites.has(favoriteKey(one.id)));
  async function toggleFavorite() {
    if (!one) return;
    const key = favoriteKey(one.id);
    const name = clean(one.name);
    const on = !favorite;
    onclose(true);
    if (await favorites.set(key, on)) notify(on ? `Added ${name} to favorites.` : `Removed ${name} from favorites.`);
  }

  const creatorId = $derived(one?.owner?.id ?? '');
  const creatorName = $derived(clean(one?.owner?.displayName ?? ''));
  const mine = $derived(!!creatorId && creatorId === session.me?.id);
  const asItems = (list: CardEmote[]): SetItem[] => list.map((e) => ({ id: e.id, name: e.shownName ?? e.name, host: e.host, animated: e.animated, files: e.files }));

  // The grid drops this menu (and its props) on close, so every value is read before that.
  function putIn(s: TargetSet, which: CardEmote[]) {
    const items = asItems(which);
    onclose(true);
    void store.put(s, items);
  }
  /** "Names in <set>": every name the one emote has in a set, and more (also when it isn't there yet). */
  function putAs(s: TargetSet) {
    if (!one) return;
    // Everything read before the menu closes: its props go with it.
    const item = { ...asItems([one])[0], name: one.name };
    const owner = one.owner?.displayName ?? null;
    onclose(false);
    store.names(s, item, owner);
  }
  /** "In set as NAME", or the names when it is there more than once. */
  const asText = (s: TargetSet) => (one ? slotsOf(s, one.id).map((n) => clean(n)).join(', ') : '');
  function takeOut(s: TargetSet, which: string[]) {
    onclose(true);
    void store.take(s, which);
  }

  async function hideCreator() {
    if (!one) return;
    const who = creatorId;
    const whoName = creatorName;
    onclose(false);
    const undo = (run: () => Promise<unknown>) => ({ label: 'Undo', run: () => void run().catch((e) => notify(listError(e), true)) });
    try {
      await personal.hideCreator(who);
      notify(`Hid all emotes by ${whoName}.`, false, { ms: 6000, action: undo(() => personal.unhideCreator(who)) });
    } catch (e) {
      notify(listError(e), true);
    }
  }

  function namesHere() {
    const e = one;
    const run = here?.names;
    onclose(false);
    if (e) run?.(e);
  }

  function removeHere() {
    const which = ids;
    const tiles = emotes;
    const run = here?.remove;
    onclose(true);
    void run?.(which, tiles);
  }

  const canDelete = $derived(!!one && !!session.me && !!deletable?.(one));
  async function deleteOne() {
    if (!one) return;
    const id = one.id;
    const name = clean(one.name);
    const done = ondeleted;
    onclose(false);
    try {
      await gql(DELETE_EMOTE, { id });
      notify(`${name} deleted.`);
      done?.(id);
    } catch (e) {
      notify(listError(e), true);
    }
  }

  async function copyLinks() {
    const text = ids.map(link).join('\n');
    onclose(true);
    const ok = await copy(text);
    notify(ok ? (one ? 'Emote link copied.' : `${count(ids.length)} links copied.`) : 'Couldn’t copy the link.', !ok);
  }

  $effect(() => {
    void x;
    void y;
    void place();
  });

  async function place() {
    await tick();
    if (!el) return;
    try {
      el.showPopover();
    } catch {
      /* no top layer: fixed position still works */
    }
    const g = 8;
    left = Math.round(Math.min(Math.max(x, g), innerWidth - g - el.offsetWidth));
    // Below the point when it fits, else above it.
    top = Math.round(y + el.offsetHeight + g > innerHeight ? Math.max(g, y - el.offsetHeight) : y);
    items()[0]?.focus({ preventScroll: true });
  }

  async function show(next: 'main' | 'sets') {
    view = next;
    query = '';
    if (next === 'sets') {
      unmarked = false;
      store.marks().catch(() => (unmarked = true));
    }
    await tick();
    // Keep it inside the window after the page changed its size.
    if (el) {
      top = Math.round(Math.max(8, Math.min(top, innerHeight - 8 - el.offsetHeight)));
      left = Math.round(Math.max(8, Math.min(left, innerWidth - 8 - el.offsetWidth)));
    }
    if (next === 'sets') (el?.querySelector<HTMLElement>('input') ?? items()[1] ?? items()[0])?.focus({ preventScroll: true });
    else el?.querySelector<HTMLElement>('[data-sub]')?.focus({ preventScroll: true });
  }

  const items = () => [...(el?.querySelectorAll<HTMLElement>('[role^="menuitem"]:not([aria-disabled="true"]), input') ?? [])];

  function onkeydown(e: KeyboardEvent) {
    const list = items();
    const active = document.activeElement as HTMLElement;
    const at = list.indexOf(active);
    let next = -1;
    if (e.key === 'ArrowDown') next = (at + 1) % list.length;
    else if (e.key === 'ArrowUp') next = (at - 1 + list.length) % list.length;
    else if (e.key === 'Home' && active.tagName !== 'INPUT') next = 0;
    else if (e.key === 'End' && active.tagName !== 'INPUT') next = list.length - 1;
    else if (e.key === 'ArrowRight' && active.hasAttribute('data-sub')) {
      e.preventDefault();
      void show('sets');
      return;
    } else if ((e.key === 'ArrowLeft' && active.tagName !== 'INPUT') || (e.key === 'Escape' && view === 'sets')) {
      if (view === 'sets') {
        e.preventDefault();
        e.stopPropagation();
        if (e.key === 'Escape' && query) query = '';
        else void show('main');
      }
      return;
    } else if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      onclose(true);
      return;
    } else if (e.key === 'Tab') {
      e.preventDefault();
      onclose(true);
      return;
    } else if (e.key === 'Enter' && active.tagName === 'INPUT') {
      const first = shownGroups[0]?.sets[0];
      if (first) {
        e.preventDefault();
        // As a click on it: an emote it holds already opens its names there.
        if (one && first.here && first.held.has(one.id)) putAs(first);
        else putIn(first, emotes);
      }
      return;
    }
    if (next >= 0) {
      e.preventDefault();
      list[next]?.focus();
    }
  }

  const pct = (s: TargetSet) => (s.capacity > 0 ? Math.min(100, (used(s) / s.capacity) * 100) : 0);
</script>

<svelte:window onscroll={() => onclose(false)} onresize={() => onclose(false)} onblur={() => onclose(false)} />
<svelte:document
  onpointerdown={(e) => {
    if (el && !el.contains(e.target as Node) && !onOpener(e.target)) onclose(false);
  }}
/>

<!-- svelte-ignore a11y_interactive_supports_focus -->
<div
  class="ui-menu menu"
  class:wide={view === 'sets'}
  data-lenis-prevent
  role="menu"
  aria-label={view === 'sets' ? `Add ${label} to` : label}
  popover="manual"
  bind:this={el}
  style:left="{left}px"
  style:top="{top}px"
  {onkeydown}
  oncontextmenu={(e) => e.preventDefault()}
  in:pop={{ duration: 120 }}
>
  {#if view === 'sets'}
    <button role="menuitem" class="ui-menu-item item back" type="button" tabindex="-1" onclick={() => show('main')}>
      <Icon name="chevron-left" size={14} /><span>Add {label} to…</span>
    </button>
    {#if filterable}
      <div class="find">
        <Icon name="search" size={13} />
        <input type="search" placeholder="Search" aria-label="Find a set" autocomplete="off" spellcheck="false" bind:value={query} />
      </div>
    {/if}
    <div class="sets">
      {#each shownGroups as g (g.key)}
        <p class="grp" role="presentation"><bdi>{g.label}</bdi>{#if g.key !== 'mine'}<span>{' · editor'}</span>{/if}</p>
        {#each g.sets as s (s.id)}
          {@const all = !!s.here && ids.every((id) => s.held.has(id))}
          <!-- One emote a set holds already: its names there ("Names in <set>"). -->
          <button role="menuitem" class="ui-menu-item item set" type="button" tabindex="-1" aria-disabled={all && !one} onclick={() => (all ? one && putAs(s) : putIn(s, emotes))}>
            <Icon name={all ? 'check' : 'folder'} size={14} />
            <span class="lbl"><bdi>{clean(s.name)}</bdi>{#if s.active}<span class="live">Live</span>{/if}{#if all && one}<span class="as">as <bdi>{asText(s)}</bdi></span>{/if}</span>
            <span class="fill" aria-hidden="true"><span class="meter" class:full={used(s) >= s.capacity}><i style:width="{pct(s)}%"></i></span>{count(used(s))}/{count(s.capacity)}</span>
            <span class="sr-only">, {count(used(s))} of {count(s.capacity)} used{all ? (one ? ', already holds it; open its names there' : ', already holds it') : ''}</span>
          </button>
        {/each}
      {:else}
        <p class="none">{sets.length ? 'No matching sets.' : 'You have no sets.'}</p>
      {/each}
      {#if unmarked}<p class="none" role="status">Couldn’t check which sets have {one ? 'it' : 'them'} already.</p>{/if}
    </div>
  {:else}
    {#if !session.me}
      {#if session.known}
        <a role="menuitem" class="ui-menu-item item" href={signin} tabindex="-1"><Icon name="plus" size={14} /><span>Sign in to add</span></a>
      {/if}
    {:else if store.error || set?.failed}
      <button role="menuitem" class="ui-menu-item item" type="button" tabindex="-1" onclick={() => (store.error || !set ? store.refresh() : store.load(set).catch(() => {}))}>
        <Icon name="plus" size={14} /><span>Couldn’t load your sets. Try again.</span>
      </button>
    {:else if !store.sets || (set && !set.here)}
      <span role="menuitem" class="ui-menu-item item" aria-disabled="true" tabindex="-1"><Icon name="plus" size={14} /><span>Loading sets…</span></span>
    {:else if !set}
      <a role="menuitem" class="ui-menu-item item" href={setsHref(session.me.id)} tabindex="-1"><Icon name="plus" size={14} /><span>Create a set first.</span></a>
    {:else}
      {#if notInTarget.length}
        <button role="menuitem" class="ui-menu-item item" type="button" tabindex="-1" onclick={() => putIn(set, emotes.filter((e) => notInTarget.includes(e.id)))}>
          <Icon name="plus" size={14} /><span class="lbl">Add {one ? '' : `${count(notInTarget.length)} `}to <bdi>{setLabel(set)}</bdi></span>
        </button>
      {/if}
      {#if one && !(here?.names && set.id === here.id)}
        <button role="menuitem" class="ui-menu-item item" type="button" tabindex="-1" onclick={() => putAs(set)}>
          <Icon name="pencil" size={14} /><span class="lbl">Names in <bdi>{setLabel(set)}</bdi>…</span>
        </button>
      {/if}
      {#if inTarget.length && set.id !== here?.id}
        <button role="menuitem" class="ui-menu-item item danger" type="button" tabindex="-1" onclick={() => takeOut(set, inTarget)}>
          <Icon name="minus" size={14} /><span class="lbl">Remove {one ? '' : `${count(inTarget.length)} `}from <bdi>{setLabel(set)}</bdi></span>
        </button>
      {/if}
      {#if sets.length > 1}
        <button role="menuitem" class="ui-menu-item item" type="button" tabindex="-1" aria-haspopup="menu" data-sub onclick={() => show('sets')}>
          <Icon name="folder" size={14} /><span class="lbl">Add to…</span><Icon name="chevron-right" size={14} />
        </button>
      {/if}
    {/if}
    {#if here?.names && one}
      <button role="menuitem" class="ui-menu-item item" type="button" tabindex="-1" onclick={namesHere}>
        <Icon name="pencil" size={14} /><span class="lbl">Names in this set…</span>
      </button>
    {/if}
    {#if here}
      <button role="menuitem" class="ui-menu-item item danger" type="button" tabindex="-1" onclick={removeHere}>
        <Icon name="minus" size={14} /><span class="lbl">Remove {one ? '' : `${count(ids.length)} `}from this set</span>
      </button>
    {/if}
    <!-- Each line belongs to rows that are there: never two in a row, never one at an end. -->
    {#if session.me || session.known || here}<hr />{/if}
    {#if one && !one.deleted}
      {#if session.me && !session.ended}
        <button role="menuitemcheckbox" aria-checked={favorite} class="ui-menu-item item favorite" type="button" tabindex="-1" onclick={toggleFavorite}>
          <Icon name="heart" size={14} /><span>Favorite</span>
        </button>
      {:else if session.known}
        <a role="menuitem" class="ui-menu-item item" href={signin} tabindex="-1"><Icon name="heart" size={14} /><span>Sign in to favorite</span></a>
      {/if}
    {/if}
    {#if one}
      <a role="menuitem" class="ui-menu-item item" href="/emotes/{one.id}" target="_blank" rel="noopener" tabindex="-1" onclick={() => onclose(false)}>
        <Icon name="open" size={14} /><span>Open in new tab</span>
      </a>
    {/if}
    <button role="menuitem" class="ui-menu-item item" type="button" tabindex="-1" onclick={copyLinks}><Icon name="link" size={14} /><span>{one ? 'Copy link' : 'Copy links'}</span></button>
    {#if session.me && one && creatorId && !mine}
      <hr />
      <button role="menuitem" class="ui-menu-item item" type="button" tabindex="-1" onclick={hideCreator}>
        <Icon name="user-x" size={14} /><span class="lbl">Hide everything by <bdi>{creatorName}</bdi></span>
      </button>
    {/if}
    {#if !selecting && onselect}
      <hr />
      <button role="menuitem" class="ui-menu-item item" type="button" tabindex="-1" onclick={onselect}><Icon name="check" size={14} /><span>Select</span></button>
    {/if}
    {#if canDelete}
      <hr />
      <Confirm label="Delete emote" confirm="Click again to delete" onconfirm={deleteOne}>
        {#snippet trigger(props)}
          <button role="menuitem" class="ui-menu-item item danger" type="button" tabindex="-1" {...props}><Icon name="trash" size={14} /><span>Delete emote</span></button>
        {/snippet}
      </Confirm>
    {/if}
  {/if}
</div>

<style>
  p { margin: 0; }
  /* The box and rows are .ui-menu and .ui-menu-item (app.css); 3px separators. */
  .menu { position: fixed; inset: auto; margin: 0; z-index: var(--z-pop); min-width: 200px; max-width: min(300px, calc(100vw - 16px)); overflow: visible; transform-origin: 0 0; }
  /* One width for the list of sets: marks that arrive later don't resize it. */
  .menu.wide { width: min(300px, calc(100vw - 16px)); }
  .item :global(svg) { flex: none; color: var(--muted); }
  .item .lbl, .item > span { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .item .lbl { flex: 1; }
  .item:focus-visible { outline: 2px solid var(--focus-ring); outline-offset: -2px; }
  .item:focus:not(:focus-visible) { outline: none; }
  .item[aria-disabled='true'] { color: var(--muted); cursor: default; }
  .item.favorite[aria-checked='true'] :global(svg) { color: var(--accent-text); fill: currentColor; }
  .danger { color: var(--red); }
  .danger :global(svg) { color: var(--red); }
  .menu :global(.cf) { display: flex; }
  .back { color: var(--muted); font-weight: 600; }
  hr { margin: var(--menu-gap) calc(-1 * var(--menu-pad)); border: 0; border-top: 1px solid var(--border); }

  .find { position: relative; display: flex; align-items: center; margin: 3px 0; }
  .find :global(svg) { position: absolute; left: 9px; color: var(--dim); pointer-events: none; }
  .find input { width: 100%; height: 28px; padding: 0 8px 0 28px; border: 1px solid var(--border-strong); border-radius: var(--radius);
    background: var(--bg); color: var(--text); font: inherit; font-size: var(--t-small); }
  .find input::-webkit-search-cancel-button { display: none; }
  .find input:focus-visible { outline: 2px solid var(--focus-ring); outline-offset: 2px; }
  .sets { max-height: min(360px, 60dvh); overflow-y: auto; overscroll-behavior: contain; }
  .grp { padding: 6px 8px 3px; font-size: var(--t-fine); font-weight: 600; color: var(--muted); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .grp span { font-weight: 400; color: var(--dim); }
  .set .lbl { display: flex; align-items: center; gap: 6px; }
  .set .lbl bdi { min-width: 0; overflow: hidden; text-overflow: ellipsis; }
  .as { min-width: 0; overflow: hidden; text-overflow: ellipsis; font-size: var(--t-fine); color: var(--dim); }
  .live { flex: none; font-size: 10px; font-weight: 700; letter-spacing: .06em; text-transform: uppercase; color: var(--green); }
  .fill { flex: none; display: inline-flex; align-items: center; gap: 6px; font-size: var(--t-fine); color: var(--dim); font-variant-numeric: tabular-nums; }
  .meter { width: 36px; height: 3px; border-radius: var(--radius-sm); background: var(--border); overflow: hidden; }
  .meter i { display: block; height: 100%; background: var(--primary); }
  .meter.full i { background: var(--red); }
  .none { padding: 8px; font-size: var(--t-small); color: var(--muted); }
  @media (hover: hover) { .item:not([aria-disabled='true']):hover { background: var(--surface-hover); } }
</style>
