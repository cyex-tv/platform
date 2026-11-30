<script lang="ts">
  // Numbered pages under an emote grid (2026/11/30, instead of Load more): first, previous, the
  // pages around the current one (pagination.ts), next and last, "Page 3 of 25", and a small
  // "Go to page" field. Every page is a real link (`href`), so it works without scripts and opens
  // in a new tab; a plain click goes through `onpage`, which moves the page (the address keeps
  // `?page=`) and brings the grid's top into view.
  import { count } from '$lib/format';
  import Icon, { type IconName } from './Icon.svelte';
  import { pageItems } from './pagination';

  type Props = {
    page: number;
    last: number;
    href: (page: number) => string;
    onpage: (page: number) => void;
    /** What the pages are of, for the landmark's name ("Emote pages"). */
    label?: string;
    busy?: boolean;
  };
  let { page, last, href, onpage, label = 'Pages', busy = false }: Props = $props();

  const items = $derived(pageItems(page, last));
  const fieldId = $props.id();
  let typed = $state('');

  function go(e: MouseEvent, to: number) {
    if (e.button !== 0 || e.ctrlKey || e.metaKey || e.shiftKey || e.altKey) return;
    e.preventDefault();
    if (to !== page && !busy) onpage(to);
  }
  function jump(e: SubmitEvent) {
    e.preventDefault();
    const n = Number.parseInt(typed, 10);
    if (!Number.isFinite(n)) return;
    const to = Math.min(Math.max(1, n), last);
    typed = '';
    if (to !== page) onpage(to);
  }
</script>

{#snippet step(to: number, icon: IconName, name: string, off: boolean, edge = false)}
  {#if off}
    <span class="pg ic" class:edge aria-hidden="true"><Icon name={icon} size={16} /></span>
  {:else}
    <a class="pg ic" class:edge href={href(to)} aria-label={name} title={name} onclick={(e) => go(e, to)}><Icon name={icon} size={16} /></a>
  {/if}
{/snippet}

{#if last > 1}
  <nav class="pagination" aria-label={label} aria-busy={busy}>
    <div class="pages">
      {@render step(1, 'chevrons-left', 'First page', page <= 1, true)}
      {@render step(page - 1, 'chevron-left', 'Previous page', page <= 1)}
      {#each items as it, i (typeof it === 'number' ? it : `gap${i}`)}
        {#if it === 'gap'}
          <span class="gap" aria-hidden="true">…</span>
        {:else}
          <a class="pg" href={href(it)} aria-current={it === page ? 'page' : undefined} aria-label="Page {it}" onclick={(e) => go(e, it)}>{count(it)}</a>
        {/if}
      {/each}
      {@render step(page + 1, 'chevron-right', 'Next page', page >= last)}
      {@render step(last, 'chevrons-right', 'Last page', page >= last, true)}
    </div>
    <div class="where">
      <span class="of">Page {count(page)} of {count(last)}</span>
      <form class="goto" novalidate onsubmit={jump}>
        <label for={fieldId}>Go to page</label>
        <input id={fieldId} type="number" inputmode="numeric" min="1" max={last} placeholder={String(page)} bind:value={typed} />
        <button class="go" type="submit" aria-label="Go to that page">Go</button>
      </form>
    </div>
  </nav>
{/if}

<style>
  .pagination { display: flex; flex-wrap: wrap; align-items: center; justify-content: center; gap: 12px 24px; }
  .pagination[aria-busy='true'] { opacity: .7; }
  .pages { display: flex; flex-wrap: wrap; align-items: center; justify-content: center; gap: 4px; }
  .pg { display: inline-grid; place-items: center; min-width: 36px; height: 36px; padding: 0 8px; border: 1px solid var(--border); border-radius: var(--radius);
    background: var(--surface); color: var(--text); font-size: var(--t-small); font-weight: 500; font-variant-numeric: tabular-nums; text-decoration: none;
    transition: background-color var(--fast), border-color var(--fast); }
  .pg.ic { padding: 0; width: 36px; color: var(--muted); }
  span.pg { opacity: .4; }
  .pg[aria-current='page'] { background: var(--bg); border-color: var(--accent-border); box-shadow: inset 0 0 0 1px var(--accent-border); color: var(--accent-text); font-weight: 700; }
  a.pg:focus-visible { outline: 2px solid var(--focus-ring); outline-offset: 2px; }
  a.pg:active { opacity: .6; transition: none; }
  @media (hover: hover) and (pointer: fine) { a.pg:not([aria-current]):hover { background: var(--surface-hover); border-color: var(--border-strong); color: var(--text); } }
  .gap { min-width: 20px; text-align: center; color: var(--dim); }
  .where { display: flex; flex-wrap: wrap; align-items: center; justify-content: center; gap: 8px 16px; font-size: var(--t-small); color: var(--muted); }
  .of { font-variant-numeric: tabular-nums; white-space: nowrap; }
  .goto { display: flex; align-items: center; gap: 6px; }
  .goto label { white-space: nowrap; }
  .goto input { width: 64px; height: 32px; padding: 0 8px; border: 1px solid var(--border-strong); border-radius: var(--radius); background: var(--bg);
    color: var(--text); font: inherit; font-size: 16px; font-variant-numeric: tabular-nums; -moz-appearance: textfield; appearance: textfield; }
  .goto input::-webkit-inner-spin-button, .goto input::-webkit-outer-spin-button { -webkit-appearance: none; margin: 0; }
  .goto input:focus-visible { outline: 2px solid var(--focus-ring); outline-offset: 0; border-color: var(--accent-border); }
  .go { height: 32px; padding: 0 12px; border: 1px solid var(--border-strong); border-radius: var(--radius); background: var(--surface); color: var(--text);
    font: inherit; font-size: var(--t-small); font-weight: 600; cursor: pointer; }
  .go:focus-visible { outline: 2px solid var(--focus-ring); outline-offset: 2px; }
  @media (hover: hover) and (pointer: fine) { .go:hover { background: var(--surface-hover); } }
  @media (pointer: coarse) { .pg { min-width: 40px; height: 40px; } .pg.ic { width: 40px; } .goto input, .go { height: 40px; } }
  /* Phones: the first and last page are already numbered, so their arrows go and one row fits. */
  @media (max-width: 479.98px) { .pg { min-width: 34px; height: 34px; padding: 0 6px; } .pg.ic { width: 34px; } .pages { gap: 3px; } .edge { display: none; } }
</style>
