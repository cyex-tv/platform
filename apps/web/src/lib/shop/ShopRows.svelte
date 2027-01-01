<script lang="ts">
  // The arranged part of the shop (ADR 0119): rows of blocks side by side, a block one item or a group of
  // them in columns. Widths and columns are numbers held to their limits by lib/shop/layout. On a narrower
  // page four blocks stand two and two (a third takes a line of its own), then all under each other, and a group keeps at most two columns.
  import type { ShopItemFieldsFragment } from '$lib/gql/graphql';
  import type { Layout } from './layout';
  import ShopTile from './ShopTile.svelte';

  type Props = { layout: Layout; items: readonly ShopItemFieldsFragment[]; name: string; signedIn: boolean; onopen: (item: ShopItemFieldsFragment) => void };
  let { layout, items, name, signedIn, onopen }: Props = $props();
  /** How many columns the last item of a group takes: the rest of its line, so an item that isn't on sale leaves no hole. */
  const last = (count: number, columns: number) => columns - ((count - 1) % columns);
  const byId = $derived(new Map(items.map((i) => [i.id, i])));
</script>

<div class="rows">
  {#each layout.rows as r, n (n)}
    <div class="row {r.height.toLowerCase()}" class:many={r.blocks.length > 2} style:--cols={r.blocks.map((b) => `minmax(0, ${b.width}fr)`).join(' ')}>
      {#each r.blocks as b (b.itemIds[0])}
        <ul class="block" class:group={b.itemIds.length > 1} style:--n={b.columns} style:--two={Math.min(2, b.columns)} style:--end={last(b.itemIds.length, b.columns)} style:--end-two={last(b.itemIds.length, Math.min(2, b.columns))}>
          {#each b.itemIds as id (id)}
            {@const item = byId.get(id)}
            {#if item}<li><ShopTile {item} {name} {signedIn} large={b.itemIds.length === 1 && b.width >= 45 && r.height !== 'SMALL'} big={b.itemIds.length === 1 && b.width >= 24 && r.height !== 'SMALL'} {onopen} /></li>{/if}
          {/each}
        </ul>
      {/each}
    </div>
  {/each}
</div>

<style>
  ul { list-style: none; margin: 0; padding: 0; }
  .rows, .row { display: grid; gap: 12px; }
  .row { grid-template-columns: var(--cols); --tall: 360px; }
  .small { --tall: 290px; }
  .large { --tall: 520px; }
  .block { display: grid; grid-template-columns: repeat(var(--n), minmax(0, 1fr)); grid-auto-rows: minmax(0, auto); gap: 12px; min-width: 0; min-height: var(--tall); }
  li { display: grid; min-width: 0; }
  li:last-child { grid-column: span var(--end); }
  .group { --pic: 176px; }
  @media (max-width: 1099.98px) {
    .many { grid-template-columns: repeat(2, minmax(0, 1fr)); }
    .many > :last-child:nth-child(odd) { grid-column: 1 / -1; }
    .block { grid-template-columns: repeat(var(--two), minmax(0, 1fr)); }
    li:last-child { grid-column: span var(--end-two); }
  }
  @media (max-width: 899.98px) {
    .row, .many { grid-template-columns: minmax(0, 1fr); }
    .many > :last-child:nth-child(odd) { grid-column: auto; }
    .block { min-height: 0; --pic: 200px; }
    .group { --pic: 176px; }
  }
  @media (max-width: 479.98px) { li:last-child { grid-column: auto; } .block { grid-template-columns: minmax(0, 1fr); } .group { --pic: 176px; } }
</style>
