<script lang="ts">
  // The cart, a sheet from the right edge of the shop (a modal dialog: focus stays inside, Esc and
  // a click outside close it, focus goes back to the Cart button). It lists what was picked, grouped
  // by who gets it ("For you", then "Gift for <name>" per person), with each item's price from the
  // shop's current list; flags what can't be bought (sold out, no longer on sale, already yours, or
  // for a gift: they own it already or can't receive gifts, as cartGiftCheck says: left out of the
  // total and of the payment), and pays for the rest at once through the same Polar window as a
  // single purchase (checkout.svelte.ts). Like the item dialog it closes when the payment window
  // opens: the page shows the progress.
  import { tick } from 'svelte';
  import { gql } from '$lib/api';
  import Avatar from '$lib/components/Avatar.svelte';
  import Dialog from '$lib/components/Dialog.svelte';
  import IconButton from '$lib/components/IconButton.svelte';
  import State from '$lib/components/State.svelte';
  import { clean, count } from '$lib/format';
  import type { ShopItemFieldsFragment } from '$lib/gql/graphql';
  import { CART_GIFT_CHECK } from '$lib/queries';
  import { cart, clearCart, removeLines, type CartTo } from './cart.svelte';
  import { buy } from './checkout.svelte';
  import ItemThumb from './ItemThumb.svelte';
  import { CART_REASON, cartLines, cartSummary, giftKey, price, type GiftCheck } from './shop';
  import { pausedGetter } from './status';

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

  // What the server said about the gift lines (recipient owns it, can't receive), and their names now.
  let checks = $state(new Map<string, GiftCheck>());
  let fresh = $state(new Map<string, { displayName: string; avatar: string | null }>());
  let asked = '';
  const gifts = $derived(cart.lines.filter((l) => l.to));
  $effect(() => {
    const want = gifts.map((l) => ({ itemId: l.itemId, recipientId: l.to!.id }));
    const sig = JSON.stringify(want);
    if (!signedIn || !want.length || sig === asked) return;
    asked = sig;
    void gql(CART_GIFT_CHECK, { lines: want })
      .then((r) => {
        if (asked !== sig) return;
        checks = new Map(r.cartGiftCheck.map((c) => [giftKey(c.itemId, c.recipientId), c]));
        fresh = new Map(r.cartGiftCheck.filter((c) => c.recipient).map((c) => [c.recipientId, { displayName: c.recipient!.displayName, avatar: c.recipient!.avatar ?? null }]));
      })
      .catch(() => {
        // Not checked: the lines count as fine, and the checkout checks again.
        if (asked === sig) asked = '';
      });
  });

  const lines = $derived(cartLines(cart.lines, items, checks));
  const sum = $derived(cartSummary(lines));
  /** Who each gift line is for, as stored with the line (the name as it is now, once checked). */
  const people = $derived(new Map(cart.lines.filter((l) => l.to).map((l) => [l.to!.id, { ...l.to!, ...(fresh.get(l.to!.id) ?? {}) } as CartTo])));
  /** The lines by recipient: yours first, then each person in the order they were first added. */
  const groups = $derived.by(() => {
    const out: { to: CartTo | null; lines: typeof lines }[] = [];
    for (const l of lines) {
      const to = l.to ? (people.get(l.to) ?? null) : null;
      let g = out.find((x) => (x.to?.id ?? null) === (l.to ?? null));
      if (!g) {
        g = { to, lines: [] };
        if (to) out.push(g);
        else out.unshift(g);
      }
      g.lines.push(l);
    }
    return out;
  });
  const flagged = $derived(lines.filter((l) => l.state !== 'ok'));
  const back = $derived(`/signin?back=${encodeURIComponent('/shop')}`);
  // Paused by staff (ADR 0076): the cart is kept and can be edited, but not paid.
  const paused = pausedGetter();
  const canPay = $derived(signedIn && loaded && sum.count > 0 && !sum.mixed && !busy && !paused());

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
    const paid = sum.ok.map((l) => {
      const to = l.to ? people.get(l.to) : null;
      return { itemId: l.itemId, recipientId: l.to, ...(to && { platform: to.platform, login: to.login }) };
    });
    const first = clean(sum.ok[0].item?.name);
    const said = await buy({ itemId: paid[0].itemId, itemName: paid.length > 1 ? `${first} + ${count(paid.length - 1)} more` : first, gift: null, to: null, cart: paid });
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
      <h2 class="ttl">Cart <span class="n" aria-label="{count(cart.lines.length)} {cart.lines.length === 1 ? 'item' : 'items'}">{count(cart.lines.length)}</span></h2>
      <IconButton icon="x" label="Close cart" size="s" tip="bottom-end" onclick={() => dialog?.close()} />
    </header>

    <div class="scroll">
      {#if !cart.lines.length}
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
        {#each groups as g (g.to?.id ?? 'me')}
          {@const who = g.to ? clean(g.to.displayName) || g.to.login : ''}
          <section class="group">
            <h3 class="for">
              {#if g.to}<Avatar src={g.to.avatar} name={who} size={20} tone="tool" /><span>Gift for <bdi>{who}</bdi></span>{:else}<span>For you</span>{/if}
            </h3>
            <ul class="rows" aria-label={g.to ? `Gift for ${who}` : 'For you'}>
              {#each g.lines as l (l.id)}
                {@const name = clean(l.item?.name) || 'Unavailable item'}
                <li class="row" class:off={l.state !== 'ok'}>
                  <ItemThumb badges={l.item?.badges ?? []} paints={l.item?.paints ?? []} size={40} />
                  <span class="what">
                    <span class="nm"><bdi>{name}</bdi></span>
                    {#if l.state !== 'ok'}<span class="why">{CART_REASON[l.state]}. Not included in the total.</span>{/if}
                  </span>
                  <span class="cost">{l.item ? price(l.item.priceCents, l.item.currency) : ''}</span>
                  <IconButton icon="trash" label={g.to ? `Remove ${name} for ${who} from cart` : `Remove ${name} from cart`} size="s" tip="top" onclick={() => removeLines(l.id)} />
                </li>
              {/each}
            </ul>
          </section>
        {/each}
        {#if flagged.length}
          <button class="btn btn-s drop" type="button" onclick={() => removeLines(...flagged.map((l) => l.id))}>
            Remove {count(flagged.length)} unavailable {flagged.length === 1 ? 'item' : 'items'}
          </button>
        {/if}
      {/if}
    </div>

    {#if cart.lines.length && loaded}
      <footer class="bar">
        <p class="total"><span>Total</span><strong class="sum">{sum.mixed ? 'Mixed currencies' : sum.count ? price(sum.total, sum.currency) : '–'}</strong></p>
        {#if sum.mixed}
          <p class="problem" role="alert">The items in your cart are priced in different currencies, and they can’t be paid together. Remove some to check out.</p>
        {:else if sum.count}
          <p class="note">Prices in {sum.currency}. Tax is added at checkout where it applies. Our <a href="/terms#shop" target="_blank" rel="noopener">terms</a> apply.</p>
        {:else}
          <p class="note">Nothing here can be bought right now.</p>
        {/if}
        {#if paused()}<p class="paused" role="status">The shop is paused, so checkout is off for now. Your cart is kept.</p>{/if}
        {#if problem}<p class="problem" role="alert">{problem}</p>{/if}
        <div class="pay">
          <button class="btn" type="button" disabled={busy} onclick={clearCart}>Empty cart</button>
          {#if signedIn || paused()}
            <button class="btn btn-primary go" type="button" disabled={!canPay} onclick={checkout}>{busy ? 'Starting…' : 'Checkout'}</button>
          {:else}
            <a class="btn btn-primary go" href={back}>Sign in to check out</a>
          {/if}
        </div>
      </footer>
    {/if}
  </div>
</Dialog>

<style>
  p, h2, h3, ul { margin: 0; }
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
  .for { display: flex; align-items: center; gap: 8px; min-width: 0; padding: 12px 16px 4px; font-size: var(--t-fine); font-weight: 600; letter-spacing: .02em; color: var(--muted); }
  .for span { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .for bdi { color: var(--text); }
  .row { display: grid; grid-template-columns: auto minmax(0, 1fr) auto auto; align-items: center; gap: 12px; padding: 12px 8px 12px 16px; border-bottom: 1px solid var(--border); }
  .what { display: grid; gap: 2px; min-width: 0; }
  .nm { font-size: var(--t-ui); font-weight: 600; line-height: 1.35; overflow-wrap: anywhere; }
  .why { font-size: var(--t-fine); color: var(--muted); }
  .cost { font-family: var(--font-mono); font-size: var(--t-ui); font-weight: 600; font-variant-numeric: tabular-nums; text-align: right; }
  .off .nm, .off .cost, .off :global(.thumb) { color: var(--dim); opacity: .6; }
  .off .why { font-weight: 600; color: var(--text); }
  .drop { margin: 12px 16px; }

  /* The footer: the total, what it means, emptying the cart beside the one action; its height doesn't change with the count. */
  .bar { display: grid; grid-template-columns: minmax(0, 1fr); gap: 8px; padding: 12px 16px calc(12px + env(safe-area-inset-bottom, 0px)); border-top: 1px solid var(--border); background: var(--elevated); }
  .total { display: flex; align-items: baseline; justify-content: space-between; gap: 12px; font-size: var(--t-ui); font-weight: 600; }
  .sum { font-family: var(--font-mono); font-size: 20px; font-weight: 600; font-variant-numeric: tabular-nums; }
  .note { font-size: var(--t-fine); color: var(--muted); }
  .note a { color: var(--text); text-decoration: underline; text-decoration-color: var(--border-strong); text-underline-offset: 2px; }
  .problem { font-size: var(--t-small); color: var(--red); }
  .paused { font-size: var(--t-small); font-weight: 600; }
  .pay { display: flex; gap: 8px; margin-top: 4px; }
  .pay .btn { flex: none; }
  .pay .go { flex: 1; min-width: 0; padding-inline: 12px; }
</style>
