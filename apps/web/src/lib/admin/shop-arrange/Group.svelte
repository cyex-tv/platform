<script lang="ts">
  // A group of items in columns. Its head (and the padding round the items) grabs the whole group; the
  // head has its columns, Split up and its own moves.
  import IconButton from '$lib/components/IconButton.svelte';
  import { MAX_COLUMNS } from '$lib/shop/layout';
  import { setColumns, split, type BoardBlock } from './board';
  import Choice from './Choice.svelte';
  import type { Editor } from './editor.svelte';
  import MoveMenu from './MoveMenu.svelte';
  import { blockMoves, keyMove } from './moves';
  import Panel from './Panel.svelte';
  import Slot from './Slot.svelte';
  import { widthEntries, type Extra } from './widths';

  let { ed, block }: { ed: Editor; block: BoardBlock } = $props();
  const label = $derived(`Group of ${block.cells.length}`);
  const columns = $derived(Array.from({ length: Math.min(MAX_COLUMNS, block.cells.length) }, (_, i) => ({ value: i + 1, label: String(i + 1) })));
  const lifted = $derived(!!ed.lifted && 'block' in ed.lifted && ed.lifted.block === block.key);
  let open = $state(false);
  const moves = () => blockMoves(ed.now, block.key, ed.kindOf);

  function key(e: KeyboardEvent) {
    if (e.ctrlKey || e.metaKey || e.altKey || e.shiftKey || ed.busy) return;
    const m = keyMove(e.key, moves());
    if (m === null) return;
    e.preventDefault();
    if (m) void ed.make(m, true);
  }
  const cols = (n: number) => void ed.apply(setColumns(ed.now, block.key, n), { say: `${n} ${n === 1 ? 'column' : 'columns'}.`, glide: true });
  /** What the head's buttons do is in the menu too: a narrow group has no room for them. */
  const extras = (): Extra[] => [
    ...(block.columns < columns.length ? [{ label: 'One more column', icon: 'plus' as const, run: () => cols(block.columns + 1) }] : []),
    ...(block.columns > 1 ? [{ label: 'One column fewer', icon: 'minus' as const, run: () => cols(block.columns - 1) }] : []),
    { label: 'Split up', icon: 'layers', run: apart },
    ...(ed.stacked ? widthEntries(ed, block.key, { block: block.key }) : []),
  ];
  function apart() {
    const first = block.cells.find((c) => c !== null);
    const { board, why } = split(ed.now, block.key);
    if (why) ed.said = `${why}.`;
    void ed.apply(board, { say: `${label} split up.`, focus: first ? { item: first } : undefined, glide: true });
  }
</script>

<div class="group" class:lifted>
  <div class="head">
    <button class="name" type="button" data-face aria-label="{label}, {block.columns} {block.columns === 1 ? 'column' : 'columns'}" aria-describedby="arrange-keys" aria-haspopup="menu" aria-expanded={open} onclick={() => (open = true)} onkeydown={key}>{label}</button>
    <span class="tools">
      <span class="wide" data-nograb>
        <Choice label="Columns" options={columns} value={block.columns} disabled={ed.busy} onpick={cols} />
        <IconButton icon="layers" label="Split up" size="s" disabled={ed.busy} onclick={apart} />
      </span>
      <MoveMenu {label} bind:open busy={ed.busy} {moves} {extras} onmove={(m) => void ed.make(m)} />
    </span>
  </div>
  <div class="cells" style:--n={block.columns}>
    {#each block.cells as c, i (c ?? `empty-${i}`)}
      <div class="cell" data-cell={c ?? ''}>{#if c}<Panel {ed} id={c} />{:else}<Slot {ed} block={block.key} at={i} />{/if}</div>
    {/each}
  </div>
</div>

<style>
  .group { display: grid; grid-template-rows: auto minmax(0, 1fr); gap: 4px; min-width: 0; height: 100%; container-type: inline-size; padding: 4px 8px 8px; border: 1px solid var(--border-strong); border-radius: var(--radius); background: var(--row-alt); cursor: grab; touch-action: manipulation; transition: border-color var(--fast); }
  .head { display: flex; align-items: center; justify-content: space-between; gap: 8px; min-width: 0; min-height: 32px; }
  .name { min-width: 0; overflow: hidden; text-overflow: ellipsis; height: 32px; padding: 0 4px; border: 0; border-radius: var(--radius); background: none; color: var(--muted); font: inherit; font-size: var(--t-fine); font-weight: 600; white-space: nowrap; cursor: grab; touch-action: manipulation; }
  .name:focus-visible { outline: 2px solid var(--focus-ring); outline-offset: -2px; }
  .wide { display: inline-flex; align-items: center; }
  @container (max-width: 289.98px) { .wide { display: none; } }
  @container (max-width: 349.98px) { :global(html[data-input='touch']) .wide { display: none; } }
  .tools { display: inline-flex; align-items: center; margin-left: auto; }
  .cells { display: grid; grid-template-columns: repeat(var(--n), minmax(0, 1fr)); grid-auto-rows: minmax(118px, 1fr); gap: 8px; min-width: 0; }
  .cell { min-width: 0; min-height: 0; }
  .lifted { border-style: dashed; }
  .lifted > * { opacity: .25; }
  :global(html[data-input='touch']) .name { height: 44px; }
  @media (hover: hover) { .group:hover:not(:has(.cells:hover)) { border-color: var(--muted); } .head:hover .name { color: var(--text); } }
</style>
