<script lang="ts">
  // The few facts on an item's picture: owned, sold out, how many are left, how long it is on sale, new.
  import LocalTime from '$lib/components/LocalTime.svelte';
  import type { ShopItemFieldsFragment } from '$lib/gql/graphql';
  import { isNew, saleEnd, stockText } from './shop';

  let { item }: { item: ShopItemFieldsFragment } = $props();
  const soldOut = $derived(item.stockLeft === 0);
  const stock = $derived(soldOut ? null : stockText(item));
  const ends = $derived(saleEnd(item));
</script>

{#if item.owned || soldOut || stock || ends || isNew(item)}
  <span class="tags">
    {#if item.owned}<span>Owned</span>{:else if isNew(item) && !soldOut}<span>New</span>{/if}
    {#if soldOut}<span>Sold out</span>{:else if stock}<span class="mono">{stock}</span>{/if}
    {#if ends}<span class="mono">{ends.label} <LocalTime iso={ends.at} /></span>{/if}
  </span>
{/if}

<style>
  .tags { position: absolute; inset: 12px 12px auto; z-index: 1; display: flex; flex-wrap: wrap; gap: 4px; pointer-events: none; }
  .tags > span { padding: 3px 8px; border-radius: var(--radius-btn); background: var(--bg); color: var(--text); font-size: var(--t-fine); font-weight: 600; line-height: 1.4; }
  .tags > .mono { font-family: var(--font-mono); font-weight: 500; font-variant-numeric: tabular-nums; }
</style>
