<script lang="ts">
  // The bar at the foot of the list and grid views, always there: the last verdict with its Undo
  // at the left, and while uploads are picked, what to do with them at the right. One height
  // either way, so picking moves nothing.
  import type { Snippet } from 'svelte';
  import { count } from '$lib/format';
  import { bottomBar } from '$lib/tool/bottom-bars.svelte';
  import { BATCH_MAX } from '../bulk';
  import LastVerdict from './LastVerdict.svelte';
  import type { Last } from './verdicts.svelte';

  type Props = {
    last: Last | null;
    next: Last | null;
    undoable: number;
    onundo: () => void;
    /** How many uploads are picked. */
    n: number;
    /** A short note in place of the count (the cap). */
    status?: string;
    onall?: () => void;
    onclear: () => void;
    /** The verdict buttons for the picked uploads. */
    children: Snippet;
  };
  let { last, next, undoable, onundo, n, status = '', onall, onclear, children }: Props = $props();
</script>

<div class="dock" class:picking={n > 0} use:bottomBar>
  <div class="last" class:idle={!undoable && !last}><LastVerdict {last} {next} {undoable} {onundo} /></div>
  {#if n}
    <div class="sel" role="region" aria-label="Selection">
      <p class="n" aria-live="polite">{#if status}{status}{:else}<b>{count(n)}</b> / {BATCH_MAX} selected{/if}</p>
      {#if onall}<button class="ui-btn ghost" type="button" onclick={onall} aria-label="Select all on this page">Select all</button>{/if}
      <button class="ui-btn ghost" type="button" onclick={onclear}>Clear</button>
      {@render children()}
    </div>
  {/if}
</div>

<style>
  .dock { position: sticky; bottom: 0; z-index: 5; container-type: inline-size; margin: 16px calc(-1 * var(--page-pad)) 0; padding: 10px var(--page-pad); border-top: 1px solid var(--border); background: var(--bg);
    display: flex; align-items: center; gap: 8px 16px; }
  .last { flex: 1; min-width: 0; }
  .sel { display: flex; align-items: center; gap: 6px; min-width: 0; }
  .n { margin: 0 6px 0 0; font-size: var(--t-small); color: var(--muted); white-space: nowrap; font-variant-numeric: tabular-nums; }
  .n b { color: var(--text); font-weight: 600; }
  /* Narrow: picking takes a line of its own over the last verdict; the bar grows upwards over the list. */
  @media (max-width: 639.98px) {
    .picking .last.idle { display: none; }
    .n { flex: 1 1 40% !important; }
    .sel > :global(.ui-btn:not(.ghost)) { flex: 1 1 auto; padding: 0 8px; }
  }
  @media (max-width: 1099.98px) {
    .dock { flex-direction: column-reverse; align-items: stretch; }
    .last { flex: none; }
    .sel { flex-wrap: wrap; }
    .n { flex: 1; }
  }
</style>
