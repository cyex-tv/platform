<script lang="ts">
  // An item as it stands in the shop, in small. All of it can be grabbed and dragged; the arrow keys
  // move it, and a click or Enter opens its moves.
  import { ITEM_STATE_TEXT, itemState, price } from '$lib/shop/shop';
  import Art from './Art.svelte';
  import type { Editor } from './editor.svelte';
  import MoveMenu from './MoveMenu.svelte';
  import { itemMoves, keyMove } from './moves';
  import { widthEntries } from './widths';

  /** `block`: the key of the block it has to itself. */
  type Props = { ed: Editor; id: string; large?: boolean; block?: string | null };
  let { ed, id, large = false, block = null }: Props = $props();
  const item = $derived(ed.items.get(id));
  const label = $derived(ed.name(id));
  const shown = $derived(item ? itemState(item) : 'on_sale');
  const lifted = $derived(!!ed.lifted && 'item' in ed.lifted && ed.lifted.item === id);
  let open = $state(false);
  let wasOpen = false;
  let el = $state<HTMLElement>();

  /** How many panels stand side by side here (the rest wraps by width). */
  const columns = () => {
    const list = [...(el?.closest('[data-shelf]')?.querySelectorAll<HTMLElement>('[data-item]') ?? [])];
    return list.filter((p) => p.offsetTop === list[0].offsetTop).length;
  };
  const moves = (cols = 0) => itemMoves(ed.now, id, ed.kindOf, cols);
  function key(e: KeyboardEvent) {
    if (e.ctrlKey || e.metaKey || e.altKey || e.shiftKey || ed.busy) return;
    const m = keyMove(e.key, moves(columns()));
    if (m === null) return;
    e.preventDefault();
    if (m) void ed.make(m, true);
  }
</script>

{#if item}
  <div class="panel" class:lifted data-item={id} bind:this={el}>
    <button class="face" type="button" data-face aria-label="{label}{shown === 'on_sale' ? '' : `, ${ITEM_STATE_TEXT[shown]}`}" aria-describedby="arrange-keys" aria-haspopup="menu" aria-expanded={open}
      onpointerdown={() => (wasOpen = open)} onclick={() => (open = !wasOpen || !open)} onkeydown={(e) => { wasOpen = false; key(e); }}>
      <span class="art"><Art {item} {large} /></span>
      <span class="foot">
        <span class="nm"><bdi>{label}</bdi></span>
        <span class="sub">{#if shown !== 'on_sale'}<b>{ITEM_STATE_TEXT[shown]}</b>{/if}<span>{price(item.priceCents, item.currency)}</span></span>
      </span>
    </button>
    <span class="corner"><MoveMenu {label} bind:open busy={ed.busy} {moves} extras={ed.stacked && block ? () => widthEntries(ed, block, { item: id }) : undefined} onmove={(m) => void ed.make(m)} /></span>
  </div>
{/if}

<style>
  .panel { position: relative; display: grid; min-width: 0; min-height: 0; height: 100%; container-type: inline-size; border: 1px solid var(--border); border-radius: var(--radius); background: var(--surface); transition: border-color var(--fast), opacity var(--fast); }
  .face { display: grid; grid-template-rows: minmax(0, 1fr) auto; min-width: 0; min-height: 0; padding: 0; border: 0; border-radius: inherit; background: none; color: var(--text); font: inherit; text-align: left; cursor: grab; touch-action: manipulation; -webkit-touch-callout: none; }
  .face:focus-visible { outline: 2px solid var(--focus-ring); outline-offset: 2px; }
  .art { position: relative; overflow: hidden; min-height: 64px; border-radius: 2px 2px 0 0; }
  .foot { display: grid; gap: 1px; min-width: 0; padding: 6px 10px 7px; }
  .nm { overflow: hidden; font-size: var(--t-fine); font-weight: 600; line-height: 1.35; text-overflow: ellipsis; white-space: nowrap; }
  .sub { display: flex; gap: 8px; overflow: hidden; font-size: 12px; line-height: 1.35; color: var(--muted); font-variant-numeric: tabular-nums; white-space: nowrap; }
  .sub b { padding: 0 5px; border-radius: var(--radius-sm); background: var(--neutral-chip); font-weight: 500; }
  .corner { position: absolute; top: 4px; right: 4px; }
  :global(html[data-input='touch']) .corner { top: 0; right: 0; }
  /* No room for it beside the picture: a click anywhere on the panel opens the same moves. */
  @container (max-width: 109.98px) { .corner:not(:focus-within) { opacity: 0; pointer-events: none; } .foot { padding-inline: 6px; } }
  /* Its place while it hangs under the pointer. */
  .lifted { border-style: dashed; border-color: var(--border-strong); }
  .lifted > * { opacity: .25; }
  @media (hover: hover) { .panel:hover { border-color: var(--border-strong); } }
</style>
