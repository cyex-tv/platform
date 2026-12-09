<script lang="ts">
  import { shortcuts } from '$lib/shell/shortcuts.svelte';

  let { hints }: { hints: { keys: string; label: string }[] } = $props();
</script>

<div class="keys" aria-hidden="true">
  {#each hints as h (h.keys)}<span class="kh"><kbd>{h.keys}</kbd>{h.label}</span>{/each}
  <button class="kh all" type="button" tabindex="-1" onclick={() => (shortcuts.open = true)}><kbd>?</kbd>All keys</button>
</div>

<style>
  .keys { display: flex; flex-wrap: wrap; align-items: center; gap: 2px 14px; min-height: 28px; margin: -6px 0 6px; font-size: var(--t-fine); color: var(--dim); }
  .kh { display: inline-flex; align-items: center; gap: 6px; padding: 0; border: 0; background: none; font: inherit; color: inherit; white-space: nowrap; }
  .kh kbd { display: inline-grid; place-items: center; min-width: 20px; height: 20px; padding: 0 5px; border: 1px solid var(--border-strong); border-radius: var(--radius-sm);
    background: var(--surface); font-family: var(--font-mono); font-size: 11px; font-weight: 600; color: var(--muted); }
  .kh.all { position: relative; margin-left: auto; cursor: pointer; }
  .kh.all::after { content: ''; position: absolute; inset: -2px -6px; } /* 24px to hit, no layout change */
  .kh.all:active { opacity: .6; }
  @media (hover: hover) { .kh.all:hover { color: var(--text); } }
  :global(html[data-input='touch']) .keys { display: none; }
</style>
