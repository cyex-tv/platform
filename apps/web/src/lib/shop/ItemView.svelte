<script lang="ts">
  // One item in full: the item large on your name in the theme you're in (ItemStage), its name and
  // price, what it is, what it holds (each badge and paint by name), and the few facts that matter
  // (stock, how long it's on sale, whether you own it). Under it, pinned so it never scrolls away:
  // Buy for the price, straight to the payment window, and the gift button (the gift dialog: who
  // gets it, then the payment). Under them, Add to cart (In cart · Remove once it is in). Signed out, Buy and Gift ask to sign in and come back to this item; the cart works for guests too.
  // The shop shows it in two places: the right panel on wide windows (variant "panel") and the
  // item dialog on narrow ones (ItemDialog). Starting a purchase calls `onstarted`: both close,
  // because the payment window opens above the page and the shop shows the progress (CheckoutStatus).
  import Icon from '$lib/components/Icon.svelte';
  import { badgeName } from '$lib/cosmetics/site-name.svelte';
  import IconButton from '$lib/components/IconButton.svelte';
  import LocalTime from '$lib/components/LocalTime.svelte';
  import { clean } from '$lib/format';
  import type { ShopItemFieldsFragment } from '$lib/gql/graphql';
  import { canAny } from '$lib/tool/can-any';
  import { notify } from '$lib/tool/notices.svelte';
  import { CART_FULL_TEXT, cart, toggleCart } from './cart.svelte';
  import { buy } from './checkout.svelte';
  import { openGift } from './gift-item.svelte';
  import ItemStage from './ItemStage.svelte';
  import ItemThumb from './ItemThumb.svelte';
  import { ITEM_STATE_TEXT, itemState, price, saleEnd, stockText } from './shop';
  import { PAUSED_SHORT, pausedGetter } from './status';

  type Props = {
    item: ShopItemFieldsFragment;
    name: string;
    signedIn: boolean;
    variant?: 'dialog' | 'panel';
    /** The id of the item's heading (the dialog names itself by it). */
    headingId?: string;
    /** The payment window is opening: the caller closes the item. */
    onstarted: () => void;
    /** Whether the item is still on screen when a start answers late (the error goes to a toast if not). */
    showing: () => boolean;
  };
  let { item, name, signedIn, variant = 'dialog', headingId = 'shop-item-title', onstarted, showing }: Props = $props();

  const uid = $props.id();
  // Paused by staff (ADR 0076): Buy, the gift and Add to cart are off, with one line saying why.
  const paused = pausedGetter();
  let busy = $state(false);
  let problem = $state<string | null>(null);
  let root = $state<HTMLElement>();

  const st = $derived(itemState(item));
  const staff = $derived(canAny('shop.manage', 'shop.items_view', 'shop.items_edit', 'shop.items_delete'));
  const stock = $derived(stockText(item));
  const ends = $derived(saleEnd(item));
  const cost = $derived(price(item.priceCents, item.currency));
  const label = $derived(clean(item.name));
  const back = $derived(`/signin?back=${encodeURIComponent(`/shop?item=${item.id}`)}`);

  const inCart = $derived(cart.ids.includes(item.id));
  const carted = $derived(item.available && !item.owned && item.stockLeft !== 0);
  function pick() {
    if (toggleCart(item.id) === 'full') problem = CART_FULL_TEXT;
    else problem = null;
  }

  /** Puts focus on the first thing to do: Buy (or the gift when it's owned), else the heading. */
  export function focusStart() {
    const go = root?.querySelector<HTMLElement>('.bar .go:not([disabled])');
    (go ?? root?.querySelector<HTMLElement>('h2'))?.focus();
  }

  async function buyIt() {
    if (busy) return;
    problem = null;
    busy = true;
    const said = await buy({ itemId: item.id, itemName: item.name, gift: null, to: null });
    busy = false;
    if (said) {
      // The item may have closed meanwhile (Escape, or another item picked): say it where they are.
      if (showing()) problem = said;
      else notify(said, true);
    } else if (showing()) onstarted();
  }
</script>

<div class="view {variant}" bind:this={root}>
  <div class="scroll">
    <ItemStage badges={item.badges} paints={item.paints} {name} size="hero" dim={item.stockLeft === 0} />
    <div class="text">
      <header class="head">
        <div class="title">
          <h2 id={headingId} tabindex="-1"><bdi>{label}</bdi></h2>
        </div>
        <p class="price">{cost}</p>
      </header>
      {#if item.description}<p class="desc">{clean(item.description)}</p>{/if}

      {#if st !== 'on_sale' || !item.available}
        <p class="note" role="status">
          {#if staff && (st === 'hidden' || st === 'deleted')}{ITEM_STATE_TEXT[st]}: visible to staff only.{:else if st === 'sold_out'}This item is sold out.{:else if st === 'scheduled'}This item isn’t available yet.{:else if st === 'ended'}This sale has ended.{:else}This item isn’t available right now.{/if}
        </p>
      {/if}

      {#if item.owned || stock || ends}
        <ul class="chips" aria-label="About this item">
          {#if item.owned}<li class="mine"><Icon name="check" size={13} stroke={2.6} />You own this</li>{/if}
          {#if stock}<li class="mono">{stock}</li>{/if}
          {#if ends}<li class="mono">{ends.label} <LocalTime iso={ends.at} /></li>{/if}
        </ul>
      {/if}

      {#if item.badges.length + item.paints.length > 0}
        <section class="inside" aria-labelledby="{uid}-in">
          <h3 class="label" id="{uid}-in">What’s inside</h3>
          <ul>
            {#each item.badges as b (b.id)}
              <li><ItemThumb badges={[b]} size={36} /><span class="what"><bdi>{clean(badgeName(b))}</bdi>{#if b.tooltip && b.tooltip !== b.name}<span class="sub"><bdi>{clean(b.tooltip)}</bdi></span>{/if}</span></li>
            {/each}
            {#each item.paints as p (p.id)}
              <li><ItemThumb paints={[p]} size={36} /><span class="what"><bdi>{clean(p.name)}</bdi></span></li>
            {/each}
          </ul>
        </section>
      {/if}
      <p class="where">Shown in Twitch and Kick chat to everyone with the cyex.tv extension.</p>
    </div>
  </div>

  <div class="bar">
    {#if problem}<p class="problem" role="alert">{problem}</p>{/if}
    {#if paused()}<p class="paused" role="status">{PAUSED_SHORT}</p>{/if}
    <div class="row">
      {#if paused()}
        {#if signedIn && item.owned}
          <button class="btn go" type="button" disabled><Icon name="gift" size={16} />Gift for {cost}</button>
        {:else}
          <button class="btn btn-primary go" type="button" disabled>Buy for {cost}</button>
          <IconButton icon="gift" label="Gift {label}. {PAUSED_SHORT}" variant="outline" tip="top" disabled />
        {/if}
      {:else if !signedIn}
        <a class="btn btn-primary go" href={back}>Sign in to buy</a>
        <IconButton icon="gift" label="Sign in to gift {label}" href={back} variant="outline" tip="top" />
      {:else if item.owned}
        <button class="btn go" type="button" disabled={!item.available} onclick={() => openGift(item)}><Icon name="gift" size={16} />Gift for {cost}</button>
      {:else}
        <button class="btn btn-primary go" type="button" disabled={busy || !item.available} onclick={buyIt}>{busy ? 'Starting…' : `Buy for ${cost}`}</button>
        <IconButton icon="gift" label="Gift {label}" variant="outline" tip="top" disabled={!item.available} onclick={() => openGift(item)} />
      {/if}
    </div>
    {#if carted}
      <button class="btn cartbtn" class:on={inCart} type="button" disabled={paused() && !inCart} aria-label={inCart ? `Remove ${label} from cart` : `Add ${label} to cart`} onclick={pick}>
        <Icon name={inCart ? 'check' : 'shopping-bag'} size={16} />{inCart ? 'In cart' : 'Add to cart'}
      </button>
    {/if}
  </div>
</div>

<style>
  p, h2, h3, ul { margin: 0; }
  .view { display: grid; grid-template-rows: minmax(0, 1fr) auto; min-width: 0; }
  .scroll { display: grid; align-content: start; min-width: 0; }
  .dialog .scroll { overflow-y: auto; overscroll-behavior: contain; }
  .scroll > :global(.stage) { border-bottom: 1px solid var(--border); }
  .text { display: grid; gap: 16px; min-width: 0; padding: 18px 16px 20px; }
  .head { display: flex; align-items: flex-start; justify-content: space-between; gap: 16px; min-width: 0; }
  .title { display: grid; gap: 4px; min-width: 0; }
  h2 { font-size: 20px; font-weight: 700; line-height: 1.25; letter-spacing: -.015em; overflow-wrap: anywhere; }
  h2:focus { outline: none; }
  h2:focus-visible { outline: 2px solid var(--focus-ring); outline-offset: 2px; border-radius: var(--radius); }
  .price { flex: none; font-family: var(--font-mono); font-size: 20px; font-weight: 600; line-height: 1.25; font-variant-numeric: tabular-nums; }
  .desc { margin-top: -6px; font-size: var(--t-small); line-height: 1.55; color: var(--muted); white-space: pre-line; overflow-wrap: anywhere; }
  .note { padding: 10px 0; border-block: 1px solid var(--border); font-size: var(--t-small); font-weight: 600; }

  .chips { list-style: none; padding: 0; display: flex; flex-wrap: wrap; gap: 6px; }
  .chips li { display: inline-flex; align-items: center; gap: 5px; height: 26px; padding: 0 9px; border: 1px solid var(--border); border-radius: var(--radius-btn);
    font-size: var(--t-fine); font-weight: 600; color: var(--muted); }
  .chips .mono { font-family: var(--font-mono); font-weight: 500; font-variant-numeric: tabular-nums; }
  .chips .mine { color: var(--text); }
  .chips .mine :global(svg) { color: var(--accent-text); }

  .inside { display: grid; gap: 8px; }
  .label { font-size: var(--t-label, 11px); font-weight: 600; letter-spacing: .06em; text-transform: uppercase; color: var(--dim); }
  .inside ul { list-style: none; padding: 0; display: grid; border-top: 1px solid var(--border); }
  .inside li { display: flex; align-items: center; gap: 12px; min-width: 0; padding: 8px 0; border-bottom: 1px solid var(--border); }
  .what { display: grid; min-width: 0; font-size: var(--t-small); font-weight: 600; line-height: 1.35; }
  .what > bdi, .sub { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .sub { font-size: var(--t-fine); font-weight: 400; color: var(--muted); }
  .where { font-size: var(--t-fine); color: var(--dim); }

  /* The actions: pinned under the content, always in view. */
  .bar { display: grid; gap: 8px; padding: 12px 16px; border-top: 1px solid var(--border); background: var(--surface); }
  .dialog .bar { background: var(--elevated); }
  .panel .bar { position: sticky; bottom: 0; z-index: 1; padding-bottom: calc(12px + env(safe-area-inset-bottom, 0px)); }
  .row { display: flex; gap: 8px; }
  .go { flex: 1; justify-content: center; }
  .go :global(svg) { color: var(--muted); }
  /* The gift button matches Buy's height (the shop's big button). */
  .bar .row :global(.ib) { width: 48px; height: 48px; }
  .cartbtn { justify-content: center; width: 100%; }
  .cartbtn :global(svg) { color: var(--muted); }
  .cartbtn.on :global(svg) { color: var(--accent-text); }
  .problem { font-size: var(--t-small); color: var(--red); }
  .paused { font-size: var(--t-small); color: var(--muted); }
</style>
