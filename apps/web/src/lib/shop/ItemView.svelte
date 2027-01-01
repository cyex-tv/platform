<script lang="ts">
  // One item in full, in the shop's pop-up (ItemDialog). On the left the try-on (TryOn): the item
  // large on your name, and in a dark or light chat. On the right its name and price, what it is, what
  // it holds (each badge and paint a button that puts it on), your own badges and paints and the name fonts
  // to mix it with (MixPicker), and the few facts that matter (stock, how long it's on sale, whether you own it).
  // Under that, pinned so it never scrolls away: Buy for the price, straight to the payment window,
  // the gift button (the gift dialog: who gets it, then the payment) and Add to cart (In cart once it
  // is in). Narrow windows stack the two sides and scroll as one, with the actions still pinned.
  // Trying on changes nothing of what you wear. It starts with the item's first badge and paint; what
  // the item lacks comes from your own look. Signed out the name is made up, there is nothing of yours
  // to mix, and Buy and Gift ask to sign in and come back to this item; the cart works for guests too.
  // Starting a purchase calls `onstarted`: the pop-up closes, because the payment window opens above
  // the page and the shop shows the progress (CheckoutStatus).
  import Icon from '$lib/components/Icon.svelte';
  import { badgeName } from '$lib/cosmetics/site-name.svelte';
  import IconButton from '$lib/components/IconButton.svelte';
  import LocalTime from '$lib/components/LocalTime.svelte';
  import { clean } from '$lib/format';
  import type { ShopItemFieldsFragment } from '$lib/gql/graphql';
  import { canAny } from '$lib/tool/can-any';
  import { looks, wantLooks, type Badge, type Paint } from '$lib/cosmetics/store.svelte';
  import { notify } from '$lib/tool/notices.svelte';
  import { session } from '$lib/tool/session.svelte';
  import { CART_FULL_TEXT, cart, toggleCart } from './cart.svelte';
  import { buy } from './checkout.svelte';
  import { openGift } from './gift-item.svelte';
  import ItemThumb from './ItemThumb.svelte';
  import MixPicker from './MixPicker.svelte';
  import TryOn from './TryOn.svelte';
  import { ITEM_STATE_TEXT, daysLine, itemState, price, saleEnd, stockText } from './shop';
  import { PAUSED_SHORT, pausedGetter } from './status';

  type Props = {
    item: ShopItemFieldsFragment;
    name: string;
    signedIn: boolean;
    /** The id of the item's heading (the dialog names itself by it). */
    headingId?: string;
    /** The payment window is opening: the caller closes the item. */
    onstarted: () => void;
    /** Whether the item is still on screen when a start answers late (the error goes to a toast if not). */
    showing: () => boolean;
  };
  let { item, name, signedIn, headingId = 'shop-item-title', onstarted, showing }: Props = $props();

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

  // What the name wears now. Nothing picked yet (undefined): the item's first of each, else your own.
  const meId = $derived(signedIn ? (session.me?.id ?? null) : null);
  $effect(() => {
    if (meId) wantLooks([meId]);
  });
  const mine = $derived(meId ? looks[meId] : undefined);
  let badgePick = $state.raw<Badge | null | undefined>(undefined);
  let paintPick = $state.raw<Paint | null | undefined>(undefined);
  let fontPick = $state<string | null | undefined>(undefined);
  const start = $derived({ badge: item.badges[0] ?? mine?.badge ?? null, paint: item.paints[0] ?? mine?.paint ?? null, font: mine?.fontId ?? null });
  const badge = $derived(badgePick !== undefined ? badgePick : start.badge);
  const paint = $derived(paintPick !== undefined ? paintPick : start.paint);
  const font = $derived(fontPick !== undefined ? fontPick : start.font);
  const caption = $derived([paint && clean(paint.name), badge && clean(badgeName(badge))].filter(Boolean).join(' + ') || 'Just your name');
  // Something else is worn than at the start: pressing what is on already changes nothing.
  const changed = $derived(badge?.id !== start.badge?.id || paint?.id !== start.paint?.id || font !== start.font);
  function reset() {
    fontPick = undefined;
    badgePick = undefined;
    paintPick = undefined;
  }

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

<div class="view" bind:this={root}>
  <TryOn {name} {badge} {paint} {font} color={mine?.nameColor} {caption} dim={item.stockLeft === 0} />
  <div class="side">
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
          <div class="hd">
            <h3 class="label" id="{uid}-in">What’s inside</h3>
            <button class="reset" class:off={!changed} type="button" disabled={!changed} onclick={reset}><Icon name="undo" size={13} />Reset look</button>
          </div>
          <ul>
            {#each item.badges as b (b.id)}
              <li><button class="piece" type="button" aria-pressed={badge?.id === b.id} onclick={() => (badgePick = b)}>
                <ItemThumb badges={[b]} size={36} /><span class="what"><bdi>{clean(badgeName(b))}</bdi><span class="sub">Badge</span></span><span class="tick">{#if badge?.id === b.id}<Icon name="check" size={14} stroke={2.6} />{/if}</span>
              </button></li>
            {/each}
            {#each item.paints as p (p.id)}
              <li><button class="piece" type="button" aria-pressed={paint?.id === p.id} onclick={() => (paintPick = p)}>
                <ItemThumb paints={[p]} size={36} /><span class="what"><bdi>{clean(p.name)}</bdi><span class="sub">Paint</span></span><span class="tick">{#if paint?.id === p.id}<Icon name="check" size={14} stroke={2.6} />{/if}</span>
              </button></li>
            {/each}
            {#if daysLine(item)}
              <li class="piece days"><Icon name="calendar" size={20} /><span class="what">{daysLine(item)}<span class="sub">After the time you already have. If yours renews, the next charge moves back by as long.</span></span></li>
            {/if}
          </ul>
        </section>
      {/if}
      <p class="where">Shown in Twitch and Kick chat to everyone with the cyex.tv extension or cyex deck.</p>
      <MixPicker {meId} {name} {item} {badge} {paint} {font} onbadge={(b) => (badgePick = b)} onpaint={(p) => (paintPick = p)} onfont={(f) => (fontPick = f)} />
      {#if !signedIn}
        <p class="where"><a href={back}>Sign in</a> to see it on your own name, together with the badges and paints you own.</p>
      {/if}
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
</div>

<style>
  p, h2, h3, ul { margin: 0; }
  .view { display: grid; grid-template-columns: minmax(0, 1.25fr) minmax(0, 1fr); grid-template-rows: minmax(0, 1fr); min-width: 0; height: 100%; }
  .side { display: grid; grid-template-rows: minmax(0, 1fr) auto; min-width: 0; border-left: 1px solid var(--border); }
  /* Your own things to mix in (MixPicker) take all the height that is left. */
  .text { display: flex; flex-direction: column; gap: 16px; min-width: 0; padding: 20px 20px 24px; overflow-y: auto; overscroll-behavior: contain; scrollbar-gutter: stable; }
  .text > * { flex-shrink: 0; }
  /* Room for the pop-up's own close button. */
  .head { display: grid; gap: 6px; min-width: 0; padding-right: 36px; }
  h2 { font-size: 24px; font-weight: 600; line-height: 1.2; letter-spacing: -.025em; overflow-wrap: anywhere; }
  h2:focus { outline: none; }
  h2:focus-visible { outline: 2px solid var(--focus-ring); outline-offset: 2px; border-radius: var(--radius); }
  .price { font-family: var(--font-mono); font-size: 18px; font-weight: 600; line-height: 1.25; font-variant-numeric: tabular-nums; }
  .desc { font-size: var(--t-small); line-height: 1.55; color: var(--muted); white-space: pre-line; overflow-wrap: anywhere; }
  .note { padding: 10px 0; border-block: 1px solid var(--border); font-size: var(--t-small); font-weight: 600; }

  .chips { list-style: none; padding: 0; display: flex; flex-wrap: wrap; gap: 6px; }
  .chips li { display: inline-flex; align-items: center; gap: 5px; height: 26px; padding: 0 9px; border: 1px solid var(--border); border-radius: var(--radius-btn);
    font-size: var(--t-fine); font-weight: 600; color: var(--muted); }
  .chips .mono { font-family: var(--font-mono); font-weight: 500; font-variant-numeric: tabular-nums; }
  .chips .mine { color: var(--text); }
  .chips .mine :global(svg) { color: var(--accent-text); }

  .inside { display: grid; gap: 4px; min-width: 0; }
  .hd { display: flex; align-items: center; justify-content: space-between; gap: 12px; min-height: 32px; }
  .label { font-size: var(--t-label, 11px); font-weight: 600; letter-spacing: .06em; text-transform: uppercase; color: var(--dim); }
  .reset { display: inline-flex; align-items: center; gap: 6px; height: 32px; padding: 0 8px; border: 0; border-radius: var(--radius-btn); background: none; color: var(--muted); font: inherit; font-size: var(--t-fine); font-weight: 600; cursor: pointer; }
  .reset.off { visibility: hidden; }
  .reset:focus-visible { outline: 2px solid var(--focus-ring); outline-offset: -2px; }
  .inside ul { list-style: none; padding: 0; display: grid; gap: 2px; }
  /* A piece: press it to wear it. The one worn has the fill and a check, whose room is always kept. */
  .piece { display: flex; align-items: center; gap: 12px; width: 100%; min-width: 0; min-height: 52px; padding: 6px 12px 6px 8px; border: 0; border-radius: var(--radius-btn); background: none; color: var(--text); font: inherit; text-align: left; cursor: pointer; transition: background-color var(--fast); }
  .piece.days { cursor: default; }
  .piece.days > :global(svg) { flex: none; width: 36px; color: var(--accent-text); }
  .piece[aria-pressed='true'] { background: var(--accent-dim); }
  .piece:focus-visible { outline: 2px solid var(--focus-ring); outline-offset: -2px; }
  .what { flex: 1; display: grid; min-width: 0; font-size: var(--t-small); font-weight: 600; line-height: 1.35; }
  .what > bdi { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .sub { font-size: var(--t-fine); font-weight: 400; color: var(--muted); }
  .tick { flex: none; display: inline-flex; width: 14px; color: var(--accent-text); }
  .where { font-size: var(--t-fine); line-height: 1.5; color: var(--muted); }
  .where a { color: var(--text); text-decoration: underline; text-decoration-color: var(--border-strong); text-underline-offset: 2px; }

  /* The actions: pinned under the content, always in view. */
  .bar { display: grid; gap: 8px; padding: 14px 20px calc(14px + env(safe-area-inset-bottom, 0px)); border-top: 1px solid var(--border); background: var(--elevated); }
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
  @media (hover: hover) {
    button.piece:hover:not([aria-pressed='true']) { background: var(--row-hover); }
    .reset:hover { background: var(--row-hover); color: var(--text); }
  }
  @media (forced-colors: active) { .piece[aria-pressed='true'] { outline: 2px solid Highlight; outline-offset: -2px; } }

  /* Narrow: the preview on top, all of it one scroll, the actions still at the bottom. */
  @media (max-width: 899.98px) {
    .view { display: block; height: auto; }
    .side { display: block; border-left: 0; border-top: 1px solid var(--border); }
    .text { overflow: visible; padding: 16px; scrollbar-gutter: auto; }
    .head { padding-right: 0; }
    .bar { position: sticky; bottom: 0; z-index: 1; padding-inline: 16px; }
  }
</style>
