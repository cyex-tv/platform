<script lang="ts">
  // What the queue is narrowed to, each with its own way out. The filters are remembered between
  // visits, so a short queue has to say why it is short. It takes the key hints' line, at the same
  // height, so nothing below moves.
  import Icon from '$lib/components/Icon.svelte';

  type Filter = { key: string; name: string; value: string; flag?: string | null };
  type Props = { filters: Filter[]; onremove: (key: string) => void; onclear: () => void };
  let { filters, onremove, onclear }: Props = $props();
</script>

<div class="af" role="group" aria-label="Filters set">
  <span class="says">Showing only</span>
  {#each filters as f (f.key)}
    <button class="f" type="button" title="Remove filter" aria-label="Remove filter {f.name}: {f.value}" onclick={() => onremove(f.key)}>
      {#if f.flag}<img src={f.flag} width="16" height="12" alt="" onerror={(ev) => ((ev.currentTarget as HTMLElement).hidden = true)} />{/if}<span class="v"><bdi>{f.value}</bdi></span><Icon name="x" size={13} />
    </button>
  {/each}
  {#if filters.length > 1}<button class="all" type="button" onclick={onclear}>Clear all</button>{/if}
</div>

<style>
  .af { display: flex; flex-wrap: wrap; align-items: center; gap: 4px 6px; min-height: 28px; margin: -6px 0 6px; font-size: var(--t-fine); color: var(--dim); }
  .says { margin-right: 2px; }
  button { font: inherit; border: 0; cursor: pointer; border-radius: var(--radius); }
  .f { display: inline-flex; align-items: center; gap: 6px; max-width: 260px; height: 24px; padding: 0 6px 0 8px; background: var(--neutral-chip); color: var(--text); font-weight: 600; }
  .f img { flex: none; border-radius: 1px; }
  .f :global(svg) { flex: none; color: var(--dim); }
  .v { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .all { height: 24px; padding: 0 6px; background: none; color: var(--muted); }
  button:focus-visible { outline: 2px solid var(--focus-ring); outline-offset: 1px; }
  @media (hover: hover) { .f:hover { background: var(--surface-hover); } .all:hover { color: var(--text); } }
  :global(html[data-input='touch']) .af button { height: var(--ctl-s); }
</style>
