<script lang="ts">
  // One titled panel of the cosmetics page (Name font, Badge, Paint, and cyex deck's own): the title,
  // what sits beside it, and the options in one grid (`.opts`). Both sides of the page use it, so
  // they look the same.
  import type { Snippet } from 'svelte';
  type Props = { id: string; title: string; /** At the end of the title row: a note, or a `.tools` row. */ aside?: Snippet; children: Snippet };
  let { id, title, aside, children }: Props = $props();
</script>

<section class="panel" aria-labelledby={id}>
  <header class="bar">
    <h2 {id}>{title}</h2>
    {@render aside?.()}
  </header>
  {@render children()}
</section>

<style>
  .panel { margin-bottom: 16px; padding: 14px 16px 16px; background: var(--surface); border: 1px solid var(--border); border-radius: var(--radius-card); }
  .bar { display: flex; flex-wrap: wrap; align-items: center; gap: 10px 16px; margin-bottom: 12px; }
  .bar h2 { flex: 1; margin: 0; font-size: 15px; font-weight: 600; }
  .panel :global(.opts) { display: grid; gap: 2px 8px; grid-template-columns: repeat(auto-fill, minmax(min(240px, 100%), 1fr)); }
  .panel :global(.none) { margin: 0; padding: 10px; color: var(--dim); font-size: var(--t-small); }
  .bar :global(.tools) { display: flex; flex-wrap: wrap; align-items: center; gap: 8px; }
  /* The search and its filter button: one unit, on a row of its own on phones. */
  .bar :global(.seek) { display: flex; align-items: center; gap: 8px; min-width: 0; }
  @media (max-width: 639.98px) {
    .bar :global(.tools) { width: 100%; }
    .bar :global(.seek) { flex: 1 1 100%; }
  }
</style>
