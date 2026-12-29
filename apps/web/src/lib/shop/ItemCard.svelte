<script lang="ts">
  // One item for sale, a card in the shop's grid (its own hairline frame, a gap to the next): the item large on
  // your own name (ItemStage), its name and price, what it is, and under it the two things to do:
  // Buy (straight to the payment window, no detour), the gift button (who gets it, in a dialog) and the cart button (in the cart: a check; again to take it out).
  // The stage and the text are one link (/shop?item=<id>) that opens the item in full in the panel
  // on the right, or the dialog on narrow windows, and in a new tab too. Owned items (bought, granted, from a code, all cosmetics, anything) have one full-width Gift
  // button in place of Buy and the small gift button. Signed out, Buy and the gift ask to sign in and come back.
  // While staff pause the shop (ADR 0076) Buy, the gift and adding to the cart are off; the notice at the top of the shop says why.
  import IconButton from '$lib/components/IconButton.svelte';
  import Icon from '$lib/components/Icon.svelte';
  import LocalTime from '$lib/components/LocalTime.svelte';
  import { clean } from '$lib/format';
  import type { ShopItemFieldsFragment } from '$lib/gql/graphql';
  import { notify } from '$lib/tool/notices.svelte';
  import { CART_FULL_TEXT, cart, toggleCart } from './cart.svelte';
  import { buy, flow } from './checkout.svelte';
  import { openGift } from './gift-item.svelte';
  import ItemStage from './ItemStage.svelte';
  import { price, saleEnd, stockText } from './shop';
  import { PAUSED_SHORT, pausedGetter } from './status';

  type Props = {
    item: ShopItemFieldsFragment;
    name: string;
    signedIn: boolean;
    /** This item is the one open in the panel. */
    current?: boolean;
    onopen: (item: ShopItemFieldsFragment) => void;
  };
  let { item, name, signedIn, current = false, onopen }: Props = $props();

  const paused = pausedGetter();
  const stock = $derived(stockText(item));
  const ends = $derived(saleEnd(item));
  const soldOut = $derived(item.stockLeft === 0);
  const starting = $derived(flow.phase === 'starting' && flow.purchase?.itemId === item.id && !flow.purchase.gift);
  const label = $derived(clean(item.name));
  const back = $derived(`/signin?back=${encodeURIComponent(`/shop?item=${item.id}`)}`);

  const inCart = $derived(cart.ids.includes(item.id));
  // Not for sale (sold out, ended, hidden) or already yours: no cart button.
  const carted = $derived(item.available && !item.owned && !soldOut);
  function pick() {
    if (toggleCart(item.id) === 'full') notify(CART_FULL_TEXT, true);
  }

  async function quick() {
    const said = await buy({ itemId: item.id, itemName: item.name, gift: null, to: null });
    if (said) notify(said, true);
  }
</script>

<li class="cell" class:gone={soldOut} class:on={current}>
  <a class="hit" href="/shop?item={encodeURIComponent(item.id)}" aria-current={current ? 'true' : undefined} data-item={item.id}
    onclick={(e) => { if (e.metaKey || e.ctrlKey || e.shiftKey || e.button) return; e.preventDefault(); onopen(item); }}>
    <ItemStage badges={item.badges} paints={item.paints} {name} dim={soldOut} />
    <span class="info">
      <span class="nm">{#if current}<Icon name="check" size={13} stroke={2.6} />{/if}<bdi>{label}</bdi></span>
      <span class="price">{price(item.priceCents, item.currency)}</span>
    </span>
    {#if (stock && !soldOut) || ends}
      <span class="facts">
        {#if stock && !soldOut}<span class="mono" class:low={(item.stockLeft ?? 99) <= 10}>{stock}</span>{/if}
        {#if stock && !soldOut && ends}<span class="dot" aria-hidden="true">·</span>{/if}
        {#if ends}<span class="mono">{ends.label} <LocalTime iso={ends.at} /></span>{/if}
      </span>
    {/if}
  </a>
  <div class="acts">
    {#if paused()}
      <!-- Paused by staff (ADR 0076): every way to buy is off; taking an item out of the cart still works. -->
      {#if signedIn && item.owned}
        <button class="btn btn-s go" type="button" disabled aria-label="Gift {label}. {PAUSED_SHORT}"><Icon name="gift" size={14} />Gift</button>
      {:else}
        <button class="btn btn-s btn-primary go" type="button" disabled aria-label="Buy {label}. {PAUSED_SHORT}">Buy</button>
        <IconButton icon="gift" label="Gift {label}. {PAUSED_SHORT}" variant="outline" tip="top" disabled />
      {/if}
      {#if carted}<IconButton icon={inCart ? 'check' : 'shopping-bag'} label={inCart ? `Remove ${label} from cart` : `Add ${label} to cart. ${PAUSED_SHORT}`} variant="outline" tip="top" class={inCart ? 'in' : ''} disabled={!inCart} onclick={pick} />{/if}
    {:else if !signedIn}
      <a class="btn btn-s btn-primary go" href={back} aria-label="Sign in to buy {label}">Buy</a>
      <IconButton icon="gift" label="Sign in to gift {label}" href={back} variant="outline" tip="top" />
      {#if carted}<IconButton icon={inCart ? 'check' : 'shopping-bag'} label={inCart ? `Remove ${label} from cart` : `Add ${label} to cart`} variant="outline" tip="top" class={inCart ? 'in' : ''} onclick={pick} />{/if}
    {:else}
      {#if item.owned}
        <button class="btn btn-s go" type="button" disabled={!item.available} aria-label="Gift {label}" onclick={() => openGift(item)}><Icon name="gift" size={14} />Gift</button>
      {:else}
        {#if soldOut}
          <span class="own go">Sold out</span>
        {:else}
          <button class="btn btn-s btn-primary go" type="button" disabled={!item.available || starting} aria-label="Buy {label} for {price(item.priceCents, item.currency)}" onclick={quick}>{starting ? 'Starting…' : 'Buy'}</button>
        {/if}
        <IconButton icon="gift" label="Gift {label}" variant="outline" tip="top" disabled={!item.available} onclick={() => openGift(item)} />
        {#if carted}<IconButton icon={inCart ? 'check' : 'shopping-bag'} label={inCart ? `Remove ${label} from cart` : `Add ${label} to cart`} variant="outline" tip="top" class={inCart ? 'in' : ''} onclick={pick} />{/if}
      {/if}
    {/if}
  </div>
</li>

<style>
  /* Its own card: a hairline frame with the card corner. Only the link is clipped to it: the buttons' tooltips reach past the card. */
  .cell { display: grid; grid-template-rows: 1fr auto; min-width: 0; border: 1px solid var(--border); border-radius: var(--radius-card); }
  .hit { display: grid; grid-template-rows: auto auto 1fr; min-width: 0; overflow: hidden; border-radius: calc(var(--radius-card) - 1px) calc(var(--radius-card) - 1px) 0 0; color: var(--text); text-decoration: none; transition: background-color var(--fast); }
  .hit:focus-visible { outline-offset: -2px; }
  .hit > :global(.stage) { border-bottom: 1px solid var(--border); }
  .info { display: flex; align-items: baseline; justify-content: space-between; gap: 12px; min-width: 0; padding: 14px 16px 2px; }
  .nm { display: inline-flex; align-items: baseline; gap: 5px; min-width: 0; font-size: var(--t-ui); font-weight: 600; line-height: 1.35; }
  .nm bdi { min-width: 0; overflow-wrap: anywhere; }
  .nm :global(svg) { flex: none; align-self: center; color: var(--accent-text); }
  .on { border-color: var(--border-strong); }
  .on .nm { font-weight: 700; }
  .price { flex: none; font-family: var(--font-mono); font-size: var(--t-ui); font-weight: 600; font-variant-numeric: tabular-nums; }
  .facts { display: flex; flex-wrap: wrap; align-items: center; align-content: start; gap: 2px 6px; min-width: 0; padding: 2px 16px 12px; font-size: var(--t-fine); color: var(--muted); }
  .dot { color: var(--dim); }
  .mono { font-family: var(--font-mono); font-variant-numeric: tabular-nums; color: var(--dim); }
  .low { color: var(--text); font-weight: 600; }
  .acts { display: flex; align-items: center; gap: 8px; padding: 0 16px 16px; }
  .go { flex: 1; justify-content: center; }
  .acts :global(.ib.in) { color: var(--accent-text); }
  .own { display: inline-flex; align-items: center; gap: 6px; height: var(--ctl-h); font-size: var(--t-small); font-weight: 600; color: var(--muted); }
  .own :global(svg) { color: var(--accent-text); }
  @media (hover: hover) {
    .hit:hover { background: var(--row-hover); }
    /* The item leans in a little under the pointer: the card answers without a light behind it. */
    .hit:hover :global(.large) { transform: scale(1.05); }
  }
</style>
