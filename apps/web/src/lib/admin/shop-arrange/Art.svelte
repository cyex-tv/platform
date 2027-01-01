<script lang="ts">
  // An item's picture at the size its panel has: the shop's own drawing, which fits
  // itself to its place.
  import ItemArt from '$lib/shop/ItemArt.svelte';
  import { GUEST } from '$lib/chatters';
  import { session } from '$lib/tool/session.svelte';
  import { clean } from '$lib/format';
  import type { Item } from './editor.svelte';

  let { item, large = false }: { item: Item; large?: boolean } = $props();
  const name = $derived(clean(session.me?.identities[0]?.displayName) || GUEST);
</script>

<span class="pic"><ItemArt badges={item.badges} paints={item.paints} {name} {large} /></span>

<style>
  .pic { position: absolute; inset: 0; display: block; overflow: hidden; pointer-events: none; }
</style>
