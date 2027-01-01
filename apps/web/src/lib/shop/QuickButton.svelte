<script lang="ts">
  // The one button beside an item's price: into the cart (a check once it is in; again to take it out),
  // or the gift for an item you own. Nothing for an item that can't be bought. While staff pause the
  // shop (ADR 0076) adding and giving are off; taking an item out of the cart still works.
  import IconButton from '$lib/components/IconButton.svelte';
  import { clean } from '$lib/format';
  import type { ShopItemFieldsFragment } from '$lib/gql/graphql';
  import { notify } from '$lib/tool/notices.svelte';
  import { CART_FULL_TEXT, cart, toggleCart } from './cart.svelte';
  import { openGift } from './gift-item.svelte';
  import { PAUSED_SHORT, pausedGetter } from './status';

  let { item, signedIn, kind }: { item: ShopItemFieldsFragment; signedIn: boolean; kind?: 'cart' | 'gift' } = $props();
  const paused = pausedGetter();
  const label = $derived(clean(item.name));
  const inCart = $derived(cart.ids.includes(item.id));
  const which = $derived(kind ?? (item.owned ? 'gift' : 'cart'));
  const cartable = $derived(item.available && !item.owned && item.stockLeft !== 0);
  const back = $derived(`/signin?back=${encodeURIComponent(`/shop?item=${item.id}`)}`);
  const off = $derived(paused() ? `. ${PAUSED_SHORT}` : '');
  function pick() {
    if (toggleCart(item.id) === 'full') notify(CART_FULL_TEXT, true);
  }
</script>

{#if which === 'cart'}
  {#if cartable}
    <IconButton icon={inCart ? 'check' : 'shopping-bag'} label={inCart ? `Remove ${label} from cart` : `Add ${label} to cart${off}`} variant="outline" tip="top"
      class={inCart ? 'in' : ''} disabled={paused() && !inCart} onclick={pick} />
  {/if}
{:else if !signedIn && !paused()}
  <IconButton icon="gift" label="Sign in to gift {label}" href={back} variant="outline" tip="top" />
{:else}
  <IconButton icon="gift" label="Gift {label}{off}" variant="outline" tip="top" disabled={paused() || !item.available} onclick={() => openGift(item)} />
{/if}
