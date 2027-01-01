<script lang="ts">
  // Add a row from a ready pattern: its empty places are filled by dragging or by clicking them.
  import Icon from '$lib/components/Icon.svelte';
  import Popover from '$lib/components/Popover.svelte';
  import { MAX_ROWS } from '$lib/shop/layout';
  import { addPattern, PATTERNS, type Pattern } from './board';
  import type { Editor } from './editor.svelte';

  let { ed }: { ed: Editor } = $props();
  let open = $state(false);
  const full = $derived(ed.board.rows.length >= MAX_ROWS);

  function add(p: Pattern) {
    open = false;
    const next = addPattern(ed.now, p);
    void ed.apply(next, { say: `${p.label} added as row ${next.rows.length}.`, focus: () => ed.root?.querySelector<HTMLElement>(`[data-row="${next.rows.at(-1)?.key}"] [data-slot]`) });
  }
</script>

<Popover label="Add a row" kind="menu" width="300px" sheet dense bind:open>
  {#snippet trigger(props)}
    <button class="ui-btn secondary small" type="button" disabled={ed.busy || full} title={full ? `There is room for ${MAX_ROWS} rows at most` : undefined} {...props}><Icon name="plus" size={14} />Add<span class="row">row</span></button>
  {/snippet}
  <div class="grid">
    {#each PATTERNS as p (p.id)}
      <button class="pat" type="button" role="menuitem" tabindex="-1" onclick={() => add(p)}>
        <span class="mini" aria-hidden="true">
          {#each p.blocks as b, i (i)}<span class="b" style:--w={b.width} style:--n={b.columns}>{#each { length: b.cells }, c (c)}<i></i>{/each}</span>{/each}
        </span>
        {p.label}
      </button>
    {/each}
  </div>
</Popover>

<style>
  .grid { display: grid; grid-template-columns: 1fr 1fr; gap: 4px; }
  .pat { display: grid; gap: 8px; align-content: start; min-width: 0; padding: 8px; border: 0; border-radius: var(--radius); background: none; color: var(--text); font: inherit; font-size: var(--menu-text); line-height: 1.3; text-align: left; cursor: pointer; }
  .pat:focus-visible { outline: 2px solid var(--focus-ring); outline-offset: -2px; }
  .mini { display: flex; gap: 3px; height: 46px; }
  .b { flex: var(--w) 1 0; display: grid; grid-template-columns: repeat(var(--n), 1fr); gap: 3px; }
  i { border-radius: 2px; background: var(--field-border); }
  @media (hover: hover) { .pat:hover { background: var(--row-hover); } }
  .row { margin-left: -4px; }
  @media (max-width: 639.98px) { .row { position: absolute; width: 1px; height: 1px; overflow: hidden; clip-path: inset(50%); } }
</style>
