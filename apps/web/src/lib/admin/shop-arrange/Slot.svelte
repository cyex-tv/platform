<script lang="ts">
  // An empty place: drop an item on it, or click it and pick one of the items that aren't in a row yet.
  import Icon from '$lib/components/Icon.svelte';
  import Popover from '$lib/components/Popover.svelte';
  import ItemThumb from '$lib/shop/ItemThumb.svelte';
  import { move, removeSlot } from './board';
  import type { Editor } from './editor.svelte';
  import { whereText } from './moves';

  let { ed, block, at }: { ed: Editor; block: string; at: number } = $props();
  let open = $state(false);
  let find = $state('');
  const q = $derived(find.trim().toLowerCase());
  const list = $derived(open ? ed.board.restIds.filter((id) => ed.name(id).toLowerCase().includes(q)) : []);
  const many = $derived(ed.board.restIds.length > 8);

  function pick(id: string) {
    open = false;
    const next = move(ed.now, { item: id }, { to: 'slot', block, at }, ed.kindOf);
    void ed.apply(next, { focus: { item: id }, say: whereText(next, { item: id }, ed.name(id), ed.kindOf) });
  }
  function remove() {
    open = false;
    void ed.apply(removeSlot(ed.now, block, at), { say: 'Empty place removed.', glide: true });
  }
</script>

<div class="place" data-nograb>
  <Popover label="Pick an item for this place" width="280px" sheet tallest={380} bind:open onclose={() => (find = '')}>
    {#snippet trigger(props)}
      <button class="slot" type="button" data-slot disabled={ed.busy} {...props}><Icon name="plus" size={18} /><span>Pick or drop an item</span></button>
    {/snippet}
    {#if many}<input class="ui-input" type="search" placeholder="Find an item" aria-label="Find an item" bind:value={find} />{/if}
    <ul>
      {#each list as id (id)}
        {@const item = ed.items.get(id)}
        <li><button class="opt" type="button" onclick={() => pick(id)}><ItemThumb badges={item?.badges} paints={item?.paints} size={28} /><bdi>{ed.name(id)}</bdi></button></li>
      {:else}
        <li class="none">{q ? 'No item with that name.' : 'Every item is in a row already. Drag one here instead.'}</li>
      {/each}
    </ul>
    {#snippet footer()}<button class="ui-btn ghost small" type="button" onclick={remove}><Icon name="x" size={14} />Remove this place</button>{/snippet}
  </Popover>
</div>

<style>
  .place { display: grid; height: 100%; min-width: 0; min-height: 0; }
  .place > :global(.pop-root) { display: grid; min-width: 0; }
  .slot { display: grid; place-content: center; justify-items: center; gap: 6px; min-width: 0; min-height: 84px; padding: 8px; overflow: hidden; border: 1px dashed var(--field-border); border-radius: var(--radius); background: var(--row-alt); color: var(--muted); font: inherit; font-size: var(--t-fine); text-align: center; cursor: pointer; transition: background-color var(--fast), color var(--fast); }
  .slot[aria-expanded='true'] { background: var(--surface-hover); color: var(--text); }
  ul { list-style: none; margin: 0; padding: 0; }
  input + ul { margin-top: 6px; }
  .opt { display: flex; align-items: center; gap: 10px; width: 100%; min-height: var(--menu-row-art); padding: 2px var(--menu-row-pad); border: 0; border-radius: var(--radius); background: none; color: var(--text); font: inherit; font-size: var(--menu-text); text-align: left; cursor: pointer; }
  .opt bdi { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .opt:focus-visible { outline: 2px solid var(--focus-ring); outline-offset: -2px; }
  :global(html[data-input='touch']) .opt { min-height: var(--menu-row-touch); }
  .none { padding: 8px; font-size: var(--t-fine); color: var(--muted); }
  @media (hover: hover) { .slot:hover { background: var(--surface-hover); color: var(--text); } .opt:hover { background: var(--row-hover); } }
</style>
