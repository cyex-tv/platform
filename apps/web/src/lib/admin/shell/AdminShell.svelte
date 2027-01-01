<script lang="ts">
  // The admin pages' frame: a full-height rail on the left (flush with the window's edge, a
  // hairline beside it, as the browse page's set rail), the page on the right. The rail sticks
  // under the header and is its own scroll container (owner rule of 2026/12/14, replacing "no
  // scroll bar of its own"): it stays mounted across admin pages, so moving between them keeps it
  // where it was instead of jumping to its top, and a current row out of view is brought into it.
  // Groups fold; the current row is bold with an accent icon. Under 900px the rail becomes a sticky "Admin" bar whose button opens the same
  // rows in a bottom sheet.
  import { untrack, type Snippet } from 'svelte';
  import BottomSheet from '$lib/components/BottomSheet.svelte';
  import Icon from '$lib/components/Icon.svelte';
  import { count as fmt, tally } from '$lib/format';
  import { arrowNav, type RailGroup } from '$lib/shell/rail';
  import '../admin.css';

  type Props = {
    groups: RailGroup[];
    /** The account isn't known yet (the server's first paint too): the rail shows placeholder rows. */
    loading?: boolean;
    children: Snippet;
  };
  let { groups, loading = false, children }: Props = $props();

  // Groups the reader folded, by label. The one holding the current row folds too (the page stays as it is, and
  // its heading is marked instead); going to a page of a folded group, from wherever, opens that group.
  let closed = $state<Record<string, boolean>>({});
  const isOpen = (g: RailGroup) => !g.toggle || !closed[g.toggle.label];
  const here = (g: RailGroup) => g.items.some((i) => i.current);
  const total = (g: RailGroup) => g.items.reduce((n, i) => n + (typeof i.count === 'number' ? i.count : 0), 0);
  const flat = $derived(groups.flatMap((g) => g.items));
  const current = $derived(flat.find((i) => i.current));
  // The rows are one Tab stop (the current row); the arrow keys move between them.
  const visible = $derived(groups.filter(isOpen).flatMap((g) => g.items));
  const stop = $derived((visible.find((i) => i.current) ?? visible[0])?.href);
  const at = $derived(current?.href);
  $effect(() => {
    void at;
    untrack(() => {
      const label = groups.find(here)?.toggle?.label;
      if (label && closed[label]) closed[label] = false;
    });
  });
  const has = (c: unknown) => c !== undefined && c !== null && c !== '';
  const shown = (c: number | string | undefined) => (typeof c === 'number' ? tally(c) : c);
  // The exact figure for the tooltip and the screen reader when the badge is compacted (1.234 → 1k).
  const exact = (c: number | string | undefined) => (typeof c === 'number' ? fmt(c) : c);

  // Brings the current row into the rail's view when it is outside it (a page opened from a link,
  // or a reload), without moving the page; a row already in view leaves the rail where it was.
  let rail = $state<HTMLElement>();
  $effect(() => {
    void current?.href;
    const box = rail;
    if (!box) return;
    const row = box.querySelector<HTMLElement>('[aria-current="page"]');
    if (!row) return;
    const top = row.getBoundingClientRect().top - box.getBoundingClientRect().top + box.scrollTop;
    const bottom = top + row.offsetHeight;
    const pad = 8;
    // What of the rail the window shows: the announcement bar above it (it scrolls away) pushes
    // its foot below the window's edge at first.
    const seen = Math.min(box.clientHeight, window.innerHeight - box.getBoundingClientRect().top);
    if (top - pad < box.scrollTop) box.scrollTop = Math.max(0, top - pad - 28);
    else if (bottom + pad > box.scrollTop + seen) box.scrollTop = bottom + pad - seen;
  });

  let sheet = $state(false);
  // Placeholder rows (label widths in %) for the rail before the permissions say which rows it has.
  const SKELETON_ROWS = [58, 44, 66, 52, 40, 62, 48, 56];
</script>

{#snippet rows(onpick?: () => void)}
  <nav class="nav" aria-label="Admin" use:arrowNav>
    {#each groups as g, gi (gi)}
      <div class="group" class:sub={!!g.toggle}>
        {#if g.toggle}
          {@const open = isOpen(g)}
          <button class="row toggle" type="button" class:here={!open && here(g)} aria-expanded={open}
            onclick={() => (closed[g.toggle!.label] = open)}>
            {#if g.toggle.icon}<Icon name={g.toggle.icon} />{/if}
            <span class="lbl">{g.toggle.label}</span>{#if !open && here(g)}<span class="sr-only">, has the page you are on</span>{/if}
            {#if !open && total(g) > 0}<span class="n" aria-hidden="true" title={fmt(total(g))}>{tally(total(g))}</span><span class="sr-only">, {fmt(total(g))}</span>{/if}
            <span class="chev" class:up={open}><Icon name="chevron-down" size={14} /></span>
          </button>
        {/if}
        {#if isOpen(g)}
          <ul class:nested={!!g.toggle}>
            {#each g.items as i (i.href)}
              <li>
                <a class="row" href={i.href} aria-current={i.current ? 'page' : undefined} tabindex={i.href === stop ? 0 : -1} onclick={() => onpick?.()}>
                  {#if i.icon}<Icon name={i.icon} />{/if}
                  <span class="lbl">{i.label}</span>
                  {#if has(i.count)}<span class="n" aria-hidden="true" title={exact(i.count)}>{shown(i.count)}</span><span class="sr-only">, {exact(i.count)}</span>{/if}
                </a>
              </li>
            {/each}
          </ul>
        {/if}
      </div>
    {/each}
  </nav>
{/snippet}

<div class="wrap adm-shell">
  <aside class="rail" aria-label="Admin sections" bind:this={rail}>
    <div class="head"><span class="label">Admin</span></div>
    {#if loading}
      <div class="nav" aria-hidden="true" data-testid="rail-skeleton">
        {#each SKELETON_ROWS as w, i (i)}<span class="row sk"><span class="ui-skeleton ic"></span><span class="ui-skeleton tx" style:width="{w}%"></span></span>{/each}
      </div>
    {:else}
      {@render rows()}
    {/if}
  </aside>

  <div class="bar">
    <button class="menu" type="button" aria-haspopup="dialog" aria-expanded={sheet} onclick={() => (sheet = true)}>
      <Icon name="menu" /><span class="k">Admin</span>{#if current}<span class="now">{current.label}</span>{/if}
      {#if current && has(current.count)}<span class="n" title={exact(current.count)} aria-label={exact(current.count)}>{shown(current.count)}</span>{/if}
      <span class="chev"><Icon name="chevron-down" size={14} /></span>
    </button>
  </div>
  <BottomSheet bind:open={sheet} label="Admin">
    <div class="in-sheet">{@render rows(() => (sheet = false))}</div>
  </BottomSheet>

  <div class="main">{@render children()}</div>
</div>

<style>
  /* --adm-top: where a page's own sticky head goes: under the site header, and on narrow windows under the admin bar too. */
  .adm-shell { display: grid; grid-template-columns: minmax(0, 1fr); align-items: start; --adm-top: calc(var(--top-h) + 62px + env(safe-area-inset-top, 0px)); }
  .main { min-width: 0; padding: var(--rail-gap) 0 48px; }
  .rail { display: none; }

  @media (min-width: 900px) {
    .adm-shell { grid-template-columns: 232px minmax(0, 1fr); column-gap: 24px; --adm-top: var(--top-h); }
    .bar { display: none; }
    /* Full height, flush with the window's left edge, a hairline on its right: the set rail's shape.
       Exactly the window's height under the header, scrolling inside itself when its rows are
       taller; a scroll that reaches its end stays in it rather than moving the page. */
    .rail { display: flex; flex-direction: column; position: sticky; top: var(--top-h); align-self: start;
      height: calc(100svh - var(--top-h)); overflow-y: auto; overscroll-behavior: contain; scrollbar-width: thin;
      scrollbar-color: var(--border-strong) transparent;
      margin-left: calc(-1 * var(--page-pad)); padding: 16px 12px 16px var(--page-pad);
      border-right: 1px solid var(--border); }
    .rail > :global(*) { flex: none; }
  }

  .head { display: flex; align-items: center; gap: 8px; min-height: 28px; padding: 0 8px; margin-bottom: 8px; }
  .label { font-size: var(--t-label); font-weight: 600; letter-spacing: .06em; text-transform: uppercase; color: var(--dim); }

  .nav { display: grid; gap: 2px; }
  .group { display: grid; gap: 1px; min-width: 0; }
  .group.sub { margin-top: 4px; }
  ul { list-style: none; margin: 0; padding: 0; display: grid; gap: 1px; }
  .row { display: flex; align-items: center; gap: 10px; width: 100%; min-height: var(--ctl-s, 32px); padding: 0 8px; border: 0; border-radius: var(--radius);
    background: none; font: inherit; font-size: var(--t-small); font-weight: 500; color: var(--muted); text-align: left; text-decoration: none;
    transition: background-color var(--fast), color var(--fast); }
  .row :global(svg) { flex: none; color: var(--dim); transition: color var(--fast); }
  .nested .row { padding-left: 34px; }
  .sk { pointer-events: none; }
  .sk .ic { flex: none; width: 16px; height: 16px; border-radius: var(--radius-sm); }
  .sk .tx { flex: none; height: 10px; border-radius: var(--radius-sm); }
  .toggle { cursor: pointer; font-size: var(--t-fine); font-weight: 600; }
  .lbl { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .n { flex: none; font-size: var(--t-fine); font-weight: 500; color: var(--dim); font-variant-numeric: tabular-nums; }
  .chev { display: inline-grid; flex: none; color: var(--dim); transition: rotate var(--base) var(--ease); }
  .chev.up { rotate: 180deg; }
  /* Selected: bold text and an accent icon (owner rule), never a fill or a bar. */
  .row[aria-current='page'], .toggle.here { color: var(--text); font-weight: 700; }
  .row[aria-current='page'] :global(svg), .toggle.here > :global(svg) { color: var(--accent-text); }
  .row:focus-visible, .menu:focus-visible { outline: 2px solid var(--focus-ring); outline-offset: -2px; }
  .row:active { opacity: .6; transition: none; }

  /* Phones and narrow windows: one sticky bar under the header; the rows open in a sheet. */
  .bar { position: sticky; top: calc(var(--top-h) + 1px + env(safe-area-inset-top, 0px)); z-index: var(--z-panel);
    margin-inline: calc(-1 * var(--page-pad)); padding: 8px var(--page-pad); background: var(--bg); border-bottom: 1px solid var(--border); }
  .menu { display: flex; align-items: center; gap: 8px; width: 100%; height: 44px; padding: 0 12px; border: 1px solid var(--border-strong);
    border-radius: var(--radius-btn); background: var(--surface); color: var(--text); font: inherit; font-size: var(--t-nav); cursor: pointer; }
  .menu :global(svg) { flex: none; color: var(--dim); }
  .menu .k { font-weight: 600; }
  .menu .now { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; color: var(--muted); }
  .menu .now::before { content: '·'; margin-right: 8px; color: var(--dim); }
  .menu .chev { margin-left: auto; }
  .in-sheet .row { min-height: 48px; font-size: var(--t-ui); }
  .in-sheet .nested .row { padding-left: 38px; }
  @media (max-height: 499.98px) { .bar { position: static; } .adm-shell { --adm-top: var(--top-h); } }

  @media (hover: hover) {
    .row:hover { background: var(--row-hover); color: var(--text); }
    .row:hover :global(svg) { color: var(--muted); }
    .row[aria-current='page']:hover :global(svg), .toggle.here:hover > :global(svg) { color: var(--accent-text); }
  }
  :global(html[data-input='touch']) .row { min-height: 44px; }
  @media (prefers-reduced-motion: reduce) { :global(html:not([data-motion='full'])) .chev { transition: none; } }
  @media (forced-colors: active) { .row[aria-current='page'] { outline: 2px solid Highlight; outline-offset: -2px; } }
</style>
