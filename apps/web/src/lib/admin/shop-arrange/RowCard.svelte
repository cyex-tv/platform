<script lang="ts">
  // A row of the shop: its bar (grab it to move the row, or use its arrows) and its blocks at the
  // widths and height they have in the shop. Phones show the blocks under each other.
  import IconButton from '$lib/components/IconButton.svelte';
  import type { Height } from '$lib/shop/layout';
  import { equalWidths, move, setHeight, type BoardRow } from './board';
  import Choice from './Choice.svelte';
  import Divider from './Divider.svelte';
  import type { Editor } from './editor.svelte';
  import Group from './Group.svelte';
  import { keyMove, rowMoves, type Move } from './moves';
  import Panel from './Panel.svelte';
  import Slot from './Slot.svelte';

  let { ed, row, at }: { ed: Editor; row: BoardRow; at: number } = $props();
  const HEIGHTS: { value: Height; label: string; short: string }[] = [{ value: 'SMALL', label: 'Small', short: 'S' }, { value: 'MEDIUM', label: 'Medium', short: 'M' }, { value: 'LARGE', label: 'Large', short: 'L' }];
  const moves = $derived(rowMoves(ed.board, row.key, ed.kindOf));
  const up = $derived(moves.find((m) => m.how === 'up'));
  const down = $derived(moves.find((m) => m.how === 'down'));
  const even = $derived(equalWidths(ed.board, row.key) !== ed.board);
  const lifted = $derived(!!ed.lifted && 'row' in ed.lifted && ed.lifted.row === row.key);
  let bar: HTMLElement;

  /** The focus stays on the arrow that was pressed, or goes to the other one at the end of the way. */
  function shift(m: Move | undefined) {
    if (m) void ed.make(m).then(() => ed.focus(() => bar.querySelector<HTMLElement>(`[data-way="${m.how}"]:not(:disabled)`) ?? bar.querySelector<HTMLElement>('[data-way]:not(:disabled)')));
  }
  function key(e: KeyboardEvent) {
    if (e.ctrlKey || e.metaKey || e.altKey || e.shiftKey || ed.busy) return;
    const m = keyMove(e.key, moves);
    if (m === null) return;
    e.preventDefault();
    if (m) void ed.make(m, true);
  }
  const remove = () => void ed.apply(move(ed.now, { row: row.key }, { to: 'out' }, ed.kindOf), { say: `Row ${at + 1} removed. Its items are in the rest.`, glide: true, focus: () => ed.root?.querySelectorAll<HTMLElement>('[data-row] > .bar [data-face]')[Math.min(at, ed.now.rows.length - 1)] });
</script>

<section class="row {row.height.toLowerCase()}" class:lifted class:stacked={ed.stacked} data-row={row.key} aria-label="Row {at + 1}">
  <div class="bar" data-bar={row.key} bind:this={bar}>
    <button class="name" type="button" data-face aria-describedby="arrange-keys" onkeydown={key}>Row {at + 1}</button>
    <span class="tools">
      <Choice label="Height" options={HEIGHTS} value={row.height} disabled={ed.busy} onpick={(h) => void ed.apply(setHeight(ed.now, row.key, h), { say: `Row ${at + 1} is ${h.toLowerCase()} now.` })} />
      <span class="acts" data-nograb>
        {#if row.blocks.length > 1 && !ed.stacked}<button class="even" type="button" disabled={ed.busy || !even} onclick={() => void ed.apply(equalWidths(ed.now, row.key), { say: 'Equal widths.' })}>Equal widths</button>{/if}
        <IconButton icon="arrow-up" label="Move row {at + 1} up" size="s" disabled={ed.busy || !up} data-way="up" onclick={() => shift(up)} />
        <IconButton icon="arrow-down" label="Move row {at + 1} down" size="s" disabled={ed.busy || !down} data-way="down" onclick={() => shift(down)} />
        <IconButton icon="x" label="Remove row {at + 1}" size="s" tip="bottom-end" disabled={ed.busy} onclick={remove} />
      </span>
    </span>
  </div>
  <div class="area" data-area>
    {#each row.blocks as b, i (b.key)}
      {@const id = b.cells[0]}
      <div class="block" style:--w={b.width} data-block={b.key} data-columns={b.columns} data-group={b.cells.length > 1 ? '' : undefined}>
        {#if ed.stacked && row.blocks.length > 1}<span class="share">{b.width}%</span>{/if}
        {#if b.cells.length > 1}
          <Group {ed} block={b} />
        {:else}
          <div class="cell" data-cell={id ?? ''}>{#if id}<Panel {ed} {id} block={b.key} large={!ed.stacked && b.width >= 45 && row.height !== 'SMALL'} />{:else}<Slot {ed} block={b.key} at={0} />{/if}</div>
        {/if}
      </div>
      {#if !ed.stacked && i < row.blocks.length - 1}<Divider {ed} {row} at={i} />{/if}
    {/each}
  </div>
</section>

<style>
  .row { --tall: 220px; min-width: 0; scroll-margin: 130px 0 24px; }
  .small { --tall: 176px; }
  .large { --tall: 320px; }
  .bar { display: flex; align-items: center; justify-content: space-between; gap: 8px; min-height: 40px; border-radius: var(--radius); cursor: grab; touch-action: manipulation; }
  .name { height: 32px; padding: 0 6px; margin-left: -6px; border: 0; border-radius: var(--radius); background: none; color: var(--text); font: inherit; font-size: var(--t-small); font-weight: 600; white-space: nowrap; cursor: grab; touch-action: manipulation; }
  .name:focus-visible { outline: 2px solid var(--focus-ring); outline-offset: -2px; }
  .tools, .acts { display: inline-flex; align-items: center; gap: 2px; }
  .tools { gap: 8px; }
  .even { height: 32px; padding: 0 9px; border: 0; border-radius: var(--radius); background: none; color: var(--muted); font: inherit; font-size: var(--t-fine); font-weight: 500; white-space: nowrap; cursor: pointer; transition: background-color var(--fast), color var(--fast); }
  .even:disabled, .acts :global(.ib:disabled) { opacity: .4; cursor: not-allowed; }
  .even:focus-visible { outline: 2px solid var(--focus-ring); outline-offset: -2px; }
  /* The widths are numbers from the layout's own helpers: whole percent, 20 to 100. */
  .area { display: flex; min-width: 0; min-height: var(--tall); }
  .block { position: relative; flex: var(--w) 1 0; display: grid; min-width: 0; }
  .cell { min-width: 0; min-height: 0; }
  .stacked .area { flex-direction: column; gap: 8px; min-height: 0; }
  .stacked .block { flex: none; }
  .stacked .cell { height: 190px; }
  .share { position: absolute; top: 8px; left: 8px; z-index: 1; padding: 2px 6px; border-radius: var(--radius-sm); background: var(--bg); color: var(--muted); font-size: 12px; font-weight: 600; font-variant-numeric: tabular-nums; pointer-events: none; }
  .stacked .block[data-group] .share { top: 11px; left: 96px; background: var(--neutral-chip); }
  .lifted .area { opacity: .3; }
  :global(html[data-input='touch']) :is(.name, .even) { height: 44px; }
  @media (max-width: 639.98px) { .tools { gap: 2px; } }
  @media (hover: hover) { .even:not(:disabled):hover { background: var(--surface-hover); color: var(--text); } }
</style>
