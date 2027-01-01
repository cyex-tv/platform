<script lang="ts">
  // The few facts about an item on sale, a line of their own under its name (never on its picture): owned,
  // sold out, how many are left, how long it is on sale, new. The line is kept free when there are none, so
  // the tiles of a row stay level.
  import LocalTime from '$lib/components/LocalTime.svelte';
  import type { ShopItemFieldsFragment } from '$lib/gql/graphql';
  import { isNew, saleEnd, stockText } from './shop';

  let { item }: { item: ShopItemFieldsFragment } = $props();
  const soldOut = $derived(item.stockLeft === 0);
  const stock = $derived(soldOut ? null : stockText(item));
  const ends = $derived(saleEnd(item));
</script>

<p class="tags">
  {#if item.owned}<span>Owned</span>{:else if isNew(item) && !soldOut}<span>New</span>{/if}
  {#if soldOut}<span>Sold out</span>{:else if stock}<span class="mono">{stock}</span>{/if}
  {#if ends}<span class="mono">{ends.label} <LocalTime iso={ends.at} /></span>{/if}
</p>

<style>
  .tags { display: flex; flex-wrap: wrap; gap: 4px; min-height: 24px; margin: 8px 0 0; }
  .tags > span { padding: 2px 8px; border-radius: var(--radius-btn); background: var(--bg); color: var(--text); font-size: var(--t-fine); font-weight: 600; line-height: 20px; }
  .tags > .mono { font-family: var(--font-mono); font-weight: 500; font-variant-numeric: tabular-nums; }
</style>
