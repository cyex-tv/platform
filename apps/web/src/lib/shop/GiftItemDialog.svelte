<script lang="ts">
  // Gift one shop item: the item with its price, who gets it (RecipientPicker: the people search,
  // as for gifting a subscription), then Polar's checkout. Opened by any gift button on the shop
  // (giftFor); it closes when the payment window opens, which a modal would hide, and the shop page
  // shows the progress (CheckoutStatus). "Add to cart" instead puts the gift for that person in the
  // cart (ADR 0074), to pay for with the rest of it. Closing with someone picked or typed asks first.
  import { tick } from 'svelte';
  import Dialog from '$lib/components/Dialog.svelte';
  import { clean } from '$lib/format';
  import { notify } from '$lib/tool/notices.svelte';
  import RecipientPicker, { type Picked } from '$lib/subscription/RecipientPicker.svelte';
  import { CART_FULL_TEXT, addToCart } from './cart.svelte';
  import { buy } from './checkout.svelte';
  import { closeGift, giftFor } from './gift-item.svelte';
  import ItemThumb from './ItemThumb.svelte';
  import { price } from './shop';
  import { PAUSED_SHORT, pausedGetter } from './status';

  let { meId }: { meId: string | null } = $props();
  // Paused by staff (ADR 0076): giving and Add to cart are off, with a line saying why.
  const paused = pausedGetter();

  let dialog = $state<Dialog>();
  let to = $state<Picked | null>(null);
  let query = $state('');
  let problem = $state<string | null>(null);
  let busy = $state(false);

  const item = $derived(giftFor.item);

  $effect(() => {
    if (item && !dialog?.isOpen()) {
      to = null;
      query = '';
      problem = null;
      void tick().then(() => {
        if (!giftFor.item || dialog?.isOpen()) return;
        dialog?.open();
        dialog?.element().querySelector<HTMLElement>('[role="combobox"]')?.focus();
      });
    }
  });
  $effect(() => {
    if (to) problem = null;
  });

  /** Puts the gift for the picked person in the cart, and closes. */
  function carry() {
    if (!item || busy) return;
    problem = null;
    if (!to) {
      problem = 'Pick who gets the gift.';
      dialog?.element().querySelector<HTMLElement>('[role="combobox"]')?.focus();
      return;
    }
    const said = addToCart(item.id, { ...to });
    if (said === 'full') problem = CART_FULL_TEXT;
    else if (said === 'exists') problem = `It’s in your cart for ${clean(to.displayName)} already.`;
    else {
      const what = `${clean(item.name)} for ${clean(to.displayName)} is in your cart.`;
      to = null;
      query = '';
      dialog?.close();
      notify(what);
    }
  }

  async function submit(e: SubmitEvent) {
    e.preventDefault();
    if (!item || busy) return;
    problem = null;
    if (!to) {
      problem = 'Pick who gets the gift.';
      dialog?.element().querySelector<HTMLElement>('[role="combobox"]')?.focus();
      return;
    }
    busy = true;
    const said = await buy({ itemId: item.id, itemName: item.name, gift: { id: to.id, platform: to.platform, login: to.login }, to: to.displayName });
    busy = false;
    if (!said) return dialog?.close();
    if (dialog?.isOpen()) problem = said;
    else notify(said, true);
  }
</script>

<Dialog bind:this={dialog} title="Send as a gift" class="gift-item" guard={!!to || !!query.trim()} {busy} onsubmit={submit} onclose={closeGift} describedby="gift-item-what">
  {#if item}
    <div class="what" id="gift-item-what">
      <ItemThumb badges={item.badges} paints={item.paints} />
      <p class="nm"><bdi>{clean(item.name)}</bdi></p>
      <p class="price">{price(item.priceCents, item.currency)}</p>
    </div>
    <RecipientPicker bind:value={to} bind:query {meId} disabled={busy} error={problem} onescape={() => dialog?.requestClose()} />
    {#if paused()}<p class="paused" role="status">{PAUSED_SHORT}</p>{:else}<p class="ui-hint">It goes straight to their cosmetics once the payment is confirmed. Our <a href="/terms#shop" target="_blank" rel="noopener">terms</a> apply. They need to have signed in to cyex.tv once.</p>{/if}
  {/if}
  {#snippet footer()}
    <button class="ui-btn secondary" type="button" disabled={busy} onclick={() => dialog?.close()}>Cancel</button>
    <button class="ui-btn secondary" type="button" disabled={busy || !item?.available || paused()} onclick={carry}>Add to cart</button>
    <button class="ui-btn primary" type="submit" disabled={busy || !item?.available || paused()}>{busy ? 'Starting…' : item ? `Give for ${price(item.priceCents, item.currency)}` : 'Give'}</button>
  {/snippet}
</Dialog>

<style>
  p { margin: 0; }
  .what { display: flex; align-items: center; gap: 12px; min-width: 0; padding: 10px 12px; border: 1px solid var(--border); border-radius: var(--radius-btn); background: var(--bg); }
  .nm { flex: 1; min-width: 0; display: grid; font-size: var(--t-ui); font-weight: 600; line-height: 1.3; }
  .nm bdi { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .price { flex: none; font-family: var(--font-mono); font-size: var(--t-ui); font-weight: 600; font-variant-numeric: tabular-nums; }
  :global(.ui-dialog.gift-item .body) { display: grid; gap: 16px; }
  .paused { font-size: var(--t-small); font-weight: 600; color: var(--text); }
</style>
