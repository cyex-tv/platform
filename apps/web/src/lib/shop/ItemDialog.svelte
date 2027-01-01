<script lang="ts">
  // The open item, at every width: ItemView in a modal pop-up over the shop. It opens and closes
  // with `item`; every opening starts clean (keyed by the item).
  // Starting a purchase closes it (the payment window opens above the page, and a modal would
  // hide it); the shop page then shows the progress (CheckoutStatus). The gift button opens the gift
  // dialog over this one.
  import { tick } from 'svelte';
  import Dialog from '$lib/components/Dialog.svelte';
  import IconButton from '$lib/components/IconButton.svelte';
  import type { ShopItemFieldsFragment } from '$lib/gql/graphql';
  import { flow } from './checkout.svelte';
  import ItemView from './ItemView.svelte';

  type Props = { item: ShopItemFieldsFragment | null; name: string; signedIn: boolean; onclose: () => void };
  let { item, name, signedIn, onclose }: Props = $props();

  let dialog: Dialog;
  let view = $state<ItemView>();

  // A gift started from here (the gift dialog over this one): the payment window needs the page.
  // Only on the change, so an item opened while an earlier purchase still shows as paid stays open.
  let was = flow.phase;
  $effect(() => {
    const now = flow.phase;
    const started = (was === 'idle' || was === 'starting' || was === 'failed' || was === 'cancelled') && now !== was && now !== 'idle' && now !== 'failed' && now !== 'starting';
    was = now;
    if (started && dialog.isOpen()) dialog.close();
  });

  $effect(() => {
    if (item && !dialog.isOpen()) {
      tick().then(() => {
        if (!item || dialog.isOpen()) return;
        dialog.open();
        view?.focusStart();
      });
    } else if (!item && dialog.isOpen()) dialog.close();
  });
</script>

<Dialog bare class="shop-item" bind:this={dialog} titleId="shop-item-title" {onclose}>
  {#if item}
    <div class="x"><IconButton icon="x" label="Close" size="s" tip="bottom-end" onclick={() => dialog.close()} /></div>
    {#key item.id}
      <ItemView bind:this={view} {item} {name} {signedIn} onstarted={() => dialog.close()} showing={() => !!dialog?.isOpen()} />
    {/key}
  {/if}
</Dialog>

<style>
  /* A fixed size on wide windows, so trying things on or opening another item never resizes it. */
  :global(.ui-dialog.shop-item) { width: min(1080px, calc(100vw - 24px)); height: min(760px, calc(100dvh - 24px)); padding: 0; overflow: hidden; }
  .x { position: absolute; top: 12px; right: 12px; z-index: 2; }
  @media (max-width: 899.98px) {
    :global(.ui-dialog.shop-item) { width: min(560px, calc(100vw - 24px)); height: auto; overflow-y: auto; overscroll-behavior: contain; }
    /* Over the scrolling content: stays in the corner, on a ground of its own. */
    .x { position: sticky; top: 10px; float: right; margin: 10px 10px -42px 0; background: var(--elevated); border-radius: var(--radius-btn); }
  }
</style>
