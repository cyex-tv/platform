<script lang="ts">
  // One item for sale, a card on a shelf of the shop: the item drawn on your own name (ItemArt) with
  // its few facts on it (ItemTags), then its name, what it is, the price and one button (the cart, or
  // the gift for an item you own). Everything but that button is one link (/shop?item=<id>) that opens
  // the item in the pop-up (ItemDialog: try it on, Buy, Gift), and in a new tab too. `shape` is the
  // shelf's: bundles get a tall picture, badges a small one.
  import { clean } from '$lib/format';
  import type { ShopItemFieldsFragment } from '$lib/gql/graphql';
  import ItemArt from './ItemArt.svelte';
  import ItemTags from './ItemTags.svelte';
  import QuickButton from './QuickButton.svelte';
  import { contentsLine, daysLine, price } from './shop';

  type Props = {
    item: ShopItemFieldsFragment;
    name: string;
    signedIn: boolean;
    shape?: 'bundles' | 'paints' | 'badges' | 'any';
    onopen: (item: ShopItemFieldsFragment) => void;
  };
  let { item, name, signedIn, shape = 'any', onopen }: Props = $props();
  const label = $derived(clean(item.name));
</script>

<li class="cell {shape}">
  <a class="hit" href="/shop?item={encodeURIComponent(item.id)}" aria-haspopup="dialog" data-item={item.id}
    onclick={(e) => { if (e.metaKey || e.ctrlKey || e.shiftKey || e.button) return; e.preventDefault(); onopen(item); }}>
    <span class="pic"><ItemTags {item} /><ItemArt badges={item.badges} paints={item.paints} days={daysLine(item)} {name} dim={item.stockLeft === 0} /></span>
    <span class="info">
      <span class="nm"><bdi>{label}</bdi></span>
      <span class="what">{contentsLine(item)}</span>
      <span class="price">{price(item.priceCents, item.currency)}</span>
    </span>
  </a>
  <span class="quick"><QuickButton {item} {signedIn} /></span>
</li>

<style>
  /* Only the link is clipped to the card: the button's tooltip reaches past it. */
  .cell { position: relative; display: grid; min-width: 0; border: 1px solid var(--border); border-radius: var(--radius-card); background: var(--surface); transition: border-color var(--fast); }
  .hit { display: grid; grid-template-rows: var(--pic, 200px) 1fr; min-width: 0; overflow: hidden; border-radius: calc(var(--radius-card) - 1px); color: var(--text); text-decoration: none; }
  .hit:focus-visible { outline-offset: 2px; }
  .bundles { --pic: 250px; }
  .paints { --pic: 190px; }
  .badges { --pic: 180px; }
  .pic { position: relative; display: block; min-width: 0; }
  /* The price sits beside the button, whose room is kept free in the corner. */
  .info { display: grid; grid-template-columns: minmax(0, 1fr) auto; align-content: start; gap: 2px 12px; min-width: 0; padding: 14px 64px 16px 16px; }
  .nm { min-width: 0; font-size: var(--t-ui); font-weight: 600; line-height: 1.35; overflow-wrap: anywhere; }
  .what { grid-column: 1; min-width: 0; font-size: var(--t-small); line-height: 1.4; color: var(--muted); }
  .price { grid-column: 2; grid-row: 1 / span 2; display: flex; align-items: center; height: var(--ctl-h); margin-top: 2px; font-family: var(--font-mono); font-size: var(--t-ui); font-weight: 600; font-variant-numeric: tabular-nums; }
  /* In line with the price, also when a neighbour's longer text makes the row taller. */
  .quick { position: absolute; right: 16px; top: calc(var(--pic, 200px) + 16px); display: grid; align-items: center; height: var(--ctl-h); }
  .badges .quick { top: auto; bottom: 16px; }
  .quick :global(.ib.in) { color: var(--accent-text); }
  /* Small cards: the price goes under the name, in line with the button. */
  .badges .info { grid-template-columns: minmax(0, 1fr); padding-right: 16px; grid-template-rows: auto 1fr auto; }
  .badges .price { grid-column: 1; grid-row: auto; align-self: end; display: flex; align-items: center; height: var(--ctl-h); margin-top: 8px; }
  @media (hover: hover) {
    .cell:hover { border-color: var(--border-strong); }
    .hit:hover :global(.in) { transform: scale(1.04); }
  }
  @media (max-width: 479.98px) { .bundles { --pic: 210px; } .badges { --pic: 140px; } .badges .info { padding: 12px; } .badges .quick { right: 12px; bottom: 12px; } }
</style>
