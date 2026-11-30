<script lang="ts">
  // A grid of EmoteTiles (the 7TV-style grid: ~150px tiles, 16px gap). One size everywhere; the
  // compact density is only for small pickers (adding emotes to a set), never a switch. Every tile
  // in a row is as tall as the row (the cells stretch, the tile fills its cell). Every emote takes
  // one cell, wide ones too (the tile fits them in its square art box). While `loading`, skeleton tiles follow
  // the items (or stand alone on a first load). `ranked` numbers the tiles (#1, #2 …) for Trending.
  import type { Snippet } from 'svelte';
  import EmoteSkeleton from './EmoteSkeleton.svelte';
  import EmoteTile, { type CardEmote, type Density } from './EmoteTile.svelte';
  import TileMenu from './browse/TileMenu.svelte';
  import type { MenuExtras } from './browse/menu-extras.svelte';

  type Props = {
    items: CardEmote[];
    density?: Density;
    creator?: boolean;
    labels?: boolean;
    loading?: boolean;
    skeletons?: number;
    empty?: string;
    /** How many of the first tiles load eagerly (above the fold). */
    eager?: number;
    label?: string;
    href?: (e: CardEmote) => string;
    /** A short status per tile (a chip in its corner), or nothing. */
    note?: (e: CardEmote) => string | undefined;
    /** Your own corner content per tile, instead of `note`. */
    status?: Snippet<[CardEmote]>;
    /** Controls under each tile (rename, remove, add), outside the tile's link. */
    below?: Snippet<[CardEmote]>;
    /** Select mode: picking toggles `id` in `picked` through `onpick`; tiles stop being links. */
    picked?: ReadonlySet<string>;
    onpick?: (e: CardEmote) => void;
    /** Number the tiles from 1 in this order (a ranking, e.g. Trending). */
    ranked?: boolean;
    /** A contact sheet (redesign round 2): the tiles share hairlines, no gaps and no cards. */
    sheet?: boolean;
    /** The cyex tile menu on right-click (and the context-menu key), with what this page adds. */
    menu?: MenuExtras | boolean;
  };
  let {
    items,
    density = 'comfortable',
    creator = true,
    labels = true,
    loading = false,
    skeletons = 12,
    empty = 'Nothing here yet.',
    eager = 0,
    label,
    href,
    note,
    status: corner,
    below,
    picked,
    onpick,
    ranked = false,
    sheet = false,
    menu = false,
  }: Props = $props();

  // ---- The tile menu (browse's), at the pointer or under the tile's corner from the keyboard.
  let open = $state<{ emote: CardEmote; x: number; y: number } | null>(null);
  let list = $state<HTMLUListElement>();
  const extras = $derived(typeof menu === 'object' ? menu : undefined);
  function oncontextmenu(ev: MouseEvent) {
    if (!menu) return;
    const li = ev.target instanceof Element ? ev.target.closest<HTMLElement>('li[data-id]') : null;
    const emote = li && items.find((e) => e.id === li.dataset.id);
    if (!li || !emote) return;
    ev.preventDefault();
    if (ev.clientX === 0 && ev.clientY === 0) {
      const r = li.getBoundingClientRect();
      open = { emote, x: r.left + 8, y: r.top + 32 };
    } else open = { emote, x: ev.clientX, y: ev.clientY };
  }
  function closeMenu(refocus: boolean) {
    const id = open?.emote.id;
    open = null;
    if (refocus && id) list?.querySelector<HTMLElement>(`li[data-id="${CSS.escape(id)}"] .tile`)?.focus();
  }

  // A long grid is a long Tab walk: with enough tiles, a "Skip results" link ahead of them (shown
  // when it has focus, like the page's skip link) moves focus to a marker just after the grid.
  const endId = $props.id();
  const long = $derived(items.length > 8 && !onpick);
  function skip(e: MouseEvent) {
    e.preventDefault();
    const end = document.getElementById(endId);
    end?.focus();
    end?.scrollIntoView({ block: 'center' });
  }
</script>

{#if items.length === 0 && !loading}
  <p class="none">{empty}</p>
{:else}
  {#if long}<a class="skip" href="#{endId}" onclick={skip}>Skip results</a>{/if}
  <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
  <ul class="grid {density}" class:contact-sheet={sheet} class:sheet aria-label={label} aria-busy={loading} bind:this={list} {oncontextmenu}>
    {#each items as e, i (e.id + (e.shownName ?? ''))}
      <li data-id={menu ? e.id : undefined}>
        {#if corner}
          <EmoteTile emote={e} {density} {creator} {labels} eager={i < eager} href={href?.(e)}>
            {#snippet status()}{@render corner(e)}{/snippet}
          </EmoteTile>
        {:else}
          <EmoteTile emote={e} {density} {creator} {labels} eager={i < eager} href={href?.(e)} note={note?.(e)}
            onpick={onpick ? () => onpick(e) : undefined} selected={picked?.has(e.id) ?? false} rank={ranked ? i + 1 : undefined} />
        {/if}
        {#if below}<div class="below">{@render below(e)}</div>{/if}
      </li>
    {/each}
    {#if loading}
      {#each Array(skeletons) as _, i (i)}
        <li><EmoteSkeleton {density} {creator} /></li>
      {/each}
    {/if}
  </ul>
  {#if long}<span class="end" id={endId} tabindex="-1"></span>{/if}
{/if}
{#if open}
  <TileMenu emotes={[open.emote]} x={open.x} y={open.y} selecting={false} here={extras?.here} deletable={extras?.deletable} ondeleted={extras?.ondeleted} onclose={closeMenu} />
{/if}

<style>
  .end { position: absolute; width: 0; height: 0; outline: none; }
  .none { padding: 24px 0; color: var(--muted); }
  .grid { list-style: none; margin: 0; padding: 0; display: grid; gap: 16px;
    grid-template-columns: repeat(auto-fill, minmax(var(--emote-tile), 1fr)); }
  .compact { grid-template-columns: repeat(auto-fill, minmax(var(--emote-tile-compact), 1fr)); gap: 8px; }
  li { min-width: 0; }
  .sheet, .sheet.compact { gap: 0; }
  .sheet li:has(.below) { gap: 0; padding-bottom: 6px; }
  li:has(.below) { display: grid; grid-template-rows: 1fr auto; gap: 6px; }
  .below { display: flex; align-items: center; justify-content: center; gap: 4px; min-height: 40px; min-width: 0; }
  @media (max-width: 639.98px) {
    .sheet, .sheet.compact { gap: 0; }
    .grid:not(.sheet) { gap: 8px; }
    .grid { grid-template-columns: repeat(auto-fill, minmax(140px, 1fr)); }
    .compact { grid-template-columns: repeat(auto-fill, minmax(96px, 1fr)); }
  }
</style>
