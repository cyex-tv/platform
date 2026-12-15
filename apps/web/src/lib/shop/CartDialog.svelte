<script lang="ts">
  // The cart, a sheet from the right edge of the shop (a modal dialog: focus stays inside, Esc and
  // a click outside close it, focus goes back to the Cart button). It lists what was picked with
  // each item's price from the shop's current list, flags what can't be bought any more (sold out,
  // no longer on sale, already yours: left out of the total and of the payment), and pays for the
  // rest at once through the same Polar window as a single purchase (checkout.svelte.ts). Like the
  // item dialog it closes when the payment window opens: the page shows the progress.
  import { tick } from 'svelte';
  import Dialog from '$lib/components/Dialog.svelte';
  import IconButton from '$lib/components/IconButton.svelte';
  import State from '$lib/components/State.svelte';
  import { clean, count } from '$lib/format';
  import type { ShopItemFieldsFragment } from '$lib/gql/graphql';
  import { cart, clearCart, removeFromCart } from './cart.svelte';
  import { buy } from './checkout.svelte';
  import ItemThumb from './ItemThumb.svelte';
  import { CART_REASON, cartLines, cartSummary, price } from './shop';

  type Props = {
    /** The shop's current list: prices and availability come from here only. */
    items: ShopItemFieldsFragment[];
    /** The list is the server's (false when it couldn't be loaded and is empty). */
    loaded: boolean;
    signedIn: boolean;
    /** Asks the page to load the shop list again (after a checkout error, so the flags are current). */
    onrefresh: () => void | Promise<void>;
  };
  let { items, loaded, signedIn, onrefresh }: Props = $props();

  let dialog = $state<Dialog>();
  let busy = $state(false);
  let problem = $state<string | null>(null);

  const lines = $derived(cartLines(cart.ids, items));
  const sum = $derived(cartSummary(lines));
  const flagged = $derived(lines.filter((l) => l.state !== 'ok'));
  const back = $derived(`/signin?back=${encodeURIComponent('/shop')}`);
  const canPay = $derived(signedIn && loaded && sum.count > 0 && !sum.mixed && !busy);

  export function open() {
    problem = null;
    // The list may be stale (it was drawn a while ago): ask for a fresh one as it opens.
    void onrefresh();
    dialog?.open();
  }
  export function close() {
    dialog?.close();
  }

  async function checkout() {
    if (!canPay) return;
    problem = null;
    busy = true;
    const ids = sum.ok.map((l) => l.id);
    const first = clean(sum.ok[0].item?.name);
    const said = await buy({ itemId: ids[0], itemName: ids.length > 1 ? `${first} + ${count(ids.length - 1)} more` : first, gift: null, to: null, cart: ids });
    busy = false;
    if (said) {
      problem = said;
      // Whatever went wrong may be an item that sold out or was bought: show the list as it is now.
      void onrefresh();
      await tick();
      return;
    }
    dialog?.close();
  }
</script>

<Dialog bind:this={dialog} label="Cart" class="cart-sheet" bare {busy}>
  <div class="cart">
    <header class="top">
      <h2 class="ttl">Cart <span class="n" aria-label="{count(cart.ids.length)} {cart.ids.length === 1 ? 'item' : 'items'}">{count(cart.ids.length)}</span></h2>
      <IconButton icon="x" label="Close cart" size="s" tip="bottom-end" onclick={() => dialog?.close()} />
    </header>

    <div class="scroll">
      {#if !cart.ids.length}
        <State bare title="Your cart is empty">
          Add badges and paints from the shop, then pay for them all at once.
          {#snippet actions()}<button class="btn btn-s" type="button" onclick={() => dialog?.close()}>Keep shopping</button>{/snippet}
        </State>
      {:else if !loaded}
        <State bare kind="error" title="Couldn’t load the shop">
          Your cart is kept, but its prices can’t be shown right now.
          {#snippet actions()}<button class="btn btn-s" type="button" onclick={() => void onrefresh()}>Try again</button>{/snippet}
        </State>
      {:else}
        <ul class="rows" aria-label="Items in your cart">
          {#each lines as l (l.id)}
            {@const name = clean(l.item?.name) || 'Unavailable item'}
            <li class="row" class:off={l.state !== 'ok'}>
              <ItemThumb badges={l.item?.badges ?? []} paints={l.item?.paints ?? []} size={40} />
              <span class="what">
                <span class="nm"><bdi>{name}</bdi></span>
                {#if l.state !== 'ok'}<span class="why">{CART_REASON[l.state]}. Not included in the total.</span>{/if}
              </span>
              <span class="cost">{l.item ? price(l.item.priceCents, l.item.currency) : ''}</span>
              <IconButton icon="trash" label="Remove {name} from cart" size="s" tip="top" onclick={() => removeFromCart(l.id)} />
            </li>
          {/each}
        </ul>
        {#if flagged.length}
          <button class="btn btn-s drop" type="button" onclick={() => removeFromCart(...flagged.map((l) => l.id))}>
            Remove {count(flagged.length)} unavailable {flagged.length === 1 ? 'item' : 'items'}
          </button>
        {/if}
      {/if}
    </div>

    {#if cart.ids.length && loaded}
      <footer class="bar">
        <p class="total"><span>Total</span><strong class="sum">{sum.mixed ? 'Mixed currencies' : sum.count ? price(sum.total, sum.currency) : '–'}</strong></p>
        {#if sum.mixed}
          <p class="problem" role="alert">The items in your cart are priced in different currencies, and they can’t be paid together. Remove some to check out.</p>
        {:else if sum.count}
          <p class="note">Prices in {sum.currency}. Tax is added at checkout where it applies.</p>
        {:else}
          <p class="note">Nothing here can be bought right now.</p>
        {/if}
        {#if problem}<p class="problem" role="alert">{problem}</p>{/if}
        {#if signedIn}
          <button class="btn btn-primary go" type="button" disabled={!canPay} onclick={checkout}>{busy ? 'Starting…' : 'Checkout'}</button>
        {:else}
          <a class="btn btn-primary go" href={back}>Sign in to check out</a>
        {/if}
        <button class="btn btn-s clear" type="button" disabled={busy} onclick={clearCart}>Empty cart</button>
      </footer>
    {/if}
  </div>
</Dialog>

<style>
  p, h2, ul { margin: 0; }
  :global(.ui-dialog.cart-sheet) {
    position: fixed; inset: 0 0 0 auto; margin: 0; width: min(420px, 100vw); height: 100dvh; max-height: 100dvh; border-radius: 0;
    border-width: 0 0 0 1px; overflow: hidden; scale: 1; translate: 24px 0;
    transition: opacity var(--out) ease-out, translate var(--out) ease-out, overlay var(--out) allow-discrete, display var(--out) allow-discrete;
  }
  :global(.ui-dialog.cart-sheet[open]) { translate: 0 0; transition-duration: var(--base); }
  @starting-style {
    :global(.ui-dialog.cart-sheet[open]) { translate: 24px 0; }
  }
  @media (prefers-reduced-motion: reduce) {
    :global(.ui-dialog.cart-sheet), :global(.ui-dialog.cart-sheet[open]) { translate: 0 0; transition-duration: .01ms; }
  }

  .cart { display: grid; grid-template-rows: auto minmax(0, 1fr) auto; height: 100%; min-width: 0; }
  .top { display: flex; align-items: center; justify-content: space-between; gap: 8px; height: 48px; padding: 0 8px 0 16px; border-bottom: 1px solid var(--border); }
  .ttl { display: inline-flex; align-items: baseline; gap: 8px; font-size: var(--t-dialog); font-weight: 600; letter-spacing: -.01em; }
  .n { font-family: var(--font-mono); font-size: var(--t-fine); font-weight: 500; font-variant-numeric: tabular-nums; color: var(--dim); }
  .scroll { overflow-y: auto; overscroll-behavior: contain; min-height: 0; }

  .rows { list-style: none; padding: 0; }
  .row { display: grid; grid-template-columns: auto minmax(0, 1fr) auto auto; align-items: center; gap: 12px; padding: 12px 8px 12px 16px; border-bottom: 1px solid var(--border); }
  .what { display: grid; gap: 2px; min-width: 0; }
  .nm { font-size: var(--t-ui); font-weight: 600; line-height: 1.35; overflow-wrap: anywhere; }
  .why { font-size: var(--t-fine); color: var(--muted); }
  .cost { font-family: var(--font-mono); font-size: var(--t-ui); font-weight: 600; font-variant-numeric: tabular-nums; text-align: right; }
  .off .nm, .off .cost, .off :global(.thumb) { color: var(--dim); opacity: .6; }
  .off .why { font-weight: 600; color: var(--text); }
  .drop { margin: 12px 16px; }

  /* The footer: the total, what it means, the one action; its height doesn't change with the count. */
  .bar { display: grid; gap: 8px; padding: 12px 16px calc(12px + env(safe-area-inset-bottom, 0px)); border-top: 1px solid var(--border); background: var(--elevated); }
  .total { display: flex; align-items: baseline; justify-content: space-between; gap: 12px; font-size: var(--t-ui); font-weight: 600; }
  .sum { font-family: var(--font-mono); font-size: 20px; font-weight: 600; font-variant-numeric: tabular-nums; }
  .note { font-size: var(--t-fine); color: var(--muted); }
  .problem { font-size: var(--t-small); color: var(--red); }
  .go { justify-content: center; width: 100%; }
  .clear { justify-self: center; color: var(--muted); }
</style>
