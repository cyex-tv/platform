<script lang="ts">
  // Numbered pages under an emote grid, as one quiet row: what this page holds on the left
  // ("51–100 of 159"), Previous, the pages around the current one (pagination.ts) and Next in the
  // middle, and the page field on the right ("Page [2] of 4": type a number, Enter jumps). The
  // numbers already include the first and last page, so there are no extra first/last arrows.
  // Every page is a real link (`href`), so it works without scripts and opens in a new tab; a plain
  // click goes through `onpage`, which moves the page (the address keeps `?page=`) and brings the
  // grid's top into view. With focus in the row, the left and right arrow keys turn the page.
  import { count } from '$lib/format';
  import Icon from './Icon.svelte';
  import { pageItems, rowsShown } from './pagination';

  type Props = {
    page: number;
    last: number;
    href: (page: number) => string;
    onpage: (page: number) => void;
    /** What the pages are of, for the landmark's name ("Emote pages"). */
    label?: string;
    busy?: boolean;
    /** With both, the row says which items this page shows ("51–100 of 159"). */
    total?: number;
    perPage?: number;
    /** There are pages past `last` not counted yet (a feed read with a cursor): "of 4+". */
    more?: boolean;
  };
  let { page, last, href, onpage, label = 'Pages', busy = false, total, perPage, more = false }: Props = $props();

  const items = $derived(pageItems(page, last));
  const range = $derived(total != null && perPage ? rowsShown(page, perPage, total) : null);
  const fieldId = $props.id();
  let typed = $state('');

  function to(n: number) {
    const p = Math.min(Math.max(1, n), last);
    if (p !== page && !busy) onpage(p);
  }
  function go(e: MouseEvent, n: number) {
    if (e.button !== 0 || e.ctrlKey || e.metaKey || e.shiftKey || e.altKey) return;
    e.preventDefault();
    to(n);
  }
  function jump(e: SubmitEvent) {
    e.preventDefault();
    const n = Number.parseInt(typed, 10);
    typed = '';
    if (Number.isFinite(n)) to(n);
  }
  function onkeydown(e: KeyboardEvent) {
    if (e.target instanceof HTMLInputElement || e.altKey || e.ctrlKey || e.metaKey) return;
    if (e.key === 'ArrowLeft' && page > 1) (e.preventDefault(), to(page - 1));
    else if (e.key === 'ArrowRight' && page < last) (e.preventDefault(), to(page + 1));
  }
</script>

{#if last > 1}
  <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
  <nav class="pagination" aria-label={label} aria-busy={busy} {onkeydown}>
    <p class="range">
      {#if range}<span class="num">{count(range[0])}–{count(range[1])}</span> of <span class="num">{count(total ?? 0)}</span>{/if}
    </p>
    <div class="pages">
      {#if page > 1}
        <a class="step" href={href(page - 1)} rel="prev" aria-label="Previous page" onclick={(e) => go(e, page - 1)}><Icon name="chevron-left" size={16} /><span class="word">Previous</span></a>
      {:else}
        <span class="step off" aria-hidden="true"><Icon name="chevron-left" size={16} /><span class="word">Previous</span></span>
      {/if}
      <ol class="nums">
        {#each items as it, i (typeof it === 'number' ? it : `gap${i}`)}
          <li>
            {#if it === 'gap'}
              <span class="gap" aria-hidden="true">…</span>
            {:else}
              <a class="pg" href={href(it)} aria-current={it === page ? 'page' : undefined} aria-label="Page {it}" onclick={(e) => go(e, it)}>{count(it)}</a>
            {/if}
          </li>
        {/each}
      </ol>
      {#if page < last}
        <a class="step" href={href(page + 1)} rel="next" aria-label="Next page" onclick={(e) => go(e, page + 1)}><span class="word">Next</span><Icon name="chevron-right" size={16} /></a>
      {:else}
        <span class="step off" aria-hidden="true"><span class="word">Next</span><Icon name="chevron-right" size={16} /></span>
      {/if}
    </div>
    <form class="goto" novalidate onsubmit={jump}>
      <label for={fieldId}>Page</label>
      <input id={fieldId} type="text" inputmode="numeric" pattern="[0-9]*" enterkeyhint="go" autocomplete="off" aria-label="Go to page"
        placeholder={String(page)} size={Math.max(2, String(last).length)} bind:value={typed} />
      <span class="num">of {count(last)}{more ? '+' : ''}</span>{#if more}<span class="sr-only"> or more</span>{/if}
    </form>
  </nav>
{/if}

<style>
  .pagination { display: grid; grid-template-columns: 1fr auto 1fr; align-items: center; gap: 12px 16px; font-size: var(--t-small); color: var(--muted); }
  .pagination[aria-busy='true'] .pages { opacity: .6; }
  .num { font-variant-numeric: tabular-nums; white-space: nowrap; }
  .range { margin: 0; white-space: nowrap; }
  .range .num { color: var(--text); }
  .pages { display: flex; align-items: center; gap: 8px; transition: opacity var(--fast); }
  .nums { display: flex; align-items: center; gap: 2px; margin: 0; padding: 0; list-style: none; }
  .pg { display: inline-grid; place-items: center; min-width: 32px; height: 32px; padding: 0 6px; border-radius: var(--radius); color: var(--muted);
    font-weight: 600; font-variant-numeric: tabular-nums; text-decoration: none; transition: background-color var(--fast), color var(--fast); }
  .pg[aria-current='page'] { background: var(--accent-dim); color: var(--accent-text); }
  .gap { display: inline-block; min-width: 20px; text-align: center; color: var(--dim); }
  .step { display: inline-flex; align-items: center; gap: 4px; height: 32px; padding: 0 10px; border: 1px solid var(--border-strong); border-radius: var(--radius);
    background: var(--surface); color: var(--text); font-weight: 600; text-decoration: none; white-space: nowrap; transition: background-color var(--fast), border-color var(--fast); }
  .step:first-child { padding-left: 6px; }
  .step:last-child { padding-right: 6px; }
  .step.off { color: var(--dim); border-color: var(--border); background: none; }
  .pg:focus-visible, .step:focus-visible { outline: 2px solid var(--focus-ring); outline-offset: 2px; }
  a.pg:active, a.step:active { opacity: .6; transition: none; }
  @media (hover: hover) {
    a.pg:not([aria-current]):hover { background: var(--surface-hover); color: var(--text); }
    a.step:hover { background: var(--surface-hover); border-color: var(--muted); }
  }
  .goto { display: flex; align-items: center; justify-content: flex-end; gap: 6px; }
  .goto input { width: auto; height: 32px; padding: 0 6px; border: 1px solid var(--border-strong); border-radius: var(--radius); background: var(--bg);
    color: var(--text); font: inherit; font-size: var(--t-nav); font-weight: 600; text-align: center; font-variant-numeric: tabular-nums; }
  .goto input::placeholder { color: var(--muted); }
  .goto input:focus-visible { outline: 2px solid var(--focus-ring); outline-offset: 2px; border-color: var(--accent-border); }
  :global(html[data-input='touch']) .pg, :global(html[data-input='touch']) .step, :global(html[data-input='touch']) .goto input { height: 40px; }
  :global(html[data-input='touch']) .pg { min-width: 40px; }
  /* Narrow: the pages get the whole first row; the range and the page field share the second. */
  @media (max-width: 719.98px) {
    .pagination { grid-template-columns: 1fr 1fr; }
    .pages { grid-column: 1 / -1; grid-row: 1; justify-content: center; }
  }
  /* Phones: Previous and Next keep only their arrows. */
  @media (max-width: 479.98px) {
    .word { position: absolute; width: 1px; height: 1px; overflow: hidden; clip-path: inset(50%); white-space: nowrap; }
    .step, .step:first-child, .step:last-child { padding: 0; width: 32px; justify-content: center; }
    .pages { gap: 4px; }
  }
  @media (max-width: 479.98px) and (hover: none) and (pointer: coarse) { .step, .step:first-child, .step:last-child { width: 40px; } .pg { min-width: 36px; } }
</style>
