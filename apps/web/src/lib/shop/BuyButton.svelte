<script lang="ts">
  // The main button of an item in the shop: Buy, straight to the payment. An item you own turns it into
  // the gift, signed out it asks to sign in and comes back to the item. What goes wrong is said in a note.
  import { clean } from '$lib/format';
  import Icon from '$lib/components/Icon.svelte';
  import type { ShopItemFieldsFragment } from '$lib/gql/graphql';
  import { notify } from '$lib/tool/notices.svelte';
  import { buy } from './checkout.svelte';
  import { openGift } from './gift-item.svelte';
  import { price } from './shop';
  import { PAUSED_SHORT, pausedGetter } from './status';

  let { item, signedIn }: { item: ShopItemFieldsFragment; signedIn: boolean } = $props();
  const paused = pausedGetter();
  let busy = $state(false);
  const label = $derived(clean(item.name));
  const cost = $derived(price(item.priceCents, item.currency));
  const soldOut = $derived(item.stockLeft === 0);
  const off = $derived(paused() || !item.available || (soldOut && !item.owned));

  async function start() {
    if (busy) return;
    busy = true;
    const said = await buy({ itemId: item.id, itemName: item.name, gift: null, to: null });
    busy = false;
    if (said) notify(said, true);
  }
</script>

{#if !signedIn && !off}
  <a class="btn btn-primary buy" href="/signin?back={encodeURIComponent(`/shop?item=${item.id}`)}" aria-label="Buy {label} for {cost}: sign in first">Buy</a>
{:else if item.owned}
  <button class="btn buy" type="button" disabled={off} title={paused() ? PAUSED_SHORT : undefined} aria-label="Gift {label} for {cost}" onclick={() => openGift(item)}><Icon name="gift" size={16} />Gift</button>
{:else}
  <button class="btn btn-primary buy" type="button" disabled={off || busy} title={paused() ? PAUSED_SHORT : undefined} aria-label={soldOut ? `${label} is sold out` : `Buy ${label} for ${cost}`} aria-busy={busy} onclick={start}>{soldOut ? 'Sold out' : busy ? 'Starting…' : 'Buy'}</button>
{/if}

<style>
  .buy { flex: 1; min-width: 0; height: var(--ctl-h); min-height: var(--ctl-h); padding-block: 0; justify-content: center; white-space: nowrap; }
</style>
