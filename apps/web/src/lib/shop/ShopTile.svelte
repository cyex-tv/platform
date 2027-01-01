<script lang="ts">
  // One item for sale, wherever it stands in the shop. The picture (the item drawn on your own name) and
  // the name are one link (/shop?item=<id>): press it to try the item on in the pop-up (ItemDialog). Under
  // it the facts, the price and the buttons: Buy, the cart and the gift. The tile fills the place it gets
  // (ADR 0119) and lays itself out by its own width: in a wide place the picture stands beside the text, with
  // the item in a small chat. `large` draws the picture bigger and says more, `big` only the
  // picture. In a narrow place only Buy stays: the cart and the gift are in the pop-up.
  import { CHATTERS } from '$lib/chatters';
  import Icon from '$lib/components/Icon.svelte';
  import PaintedName from '$lib/cosmetics/PaintedName.svelte';
  import { looks } from '$lib/cosmetics/store.svelte';
  import { clean } from '$lib/format';
  import type { ShopItemFieldsFragment } from '$lib/gql/graphql';
  import { session } from '$lib/tool/session.svelte';
  import BuyButton from './BuyButton.svelte';
  import ItemArt from './ItemArt.svelte';
  import ItemTags from './ItemTags.svelte';
  import QuickButton from './QuickButton.svelte';
  import { contentsLine, daysLine, price } from './shop';

  type Props = { item: ShopItemFieldsFragment; name: string; signedIn: boolean; large?: boolean; big?: boolean; onopen: (item: ShopItemFieldsFragment) => void };
  let { item, name, signedIn, large = false, big = large, onopen }: Props = $props();
  const label = $derived(clean(item.name));
  const days = $derived(daysLine(item));
  const mine = $derived(session.me ? looks[session.me.id] : undefined);
  const badge = $derived(item.badges[0] ?? mine?.badge ?? null);
  const paint = $derived(item.paints[0] ?? mine?.paint ?? null);

  // Made-up people (chatters.ts), in colours a chat would give them.
  const CHAT = [{ who: CHATTERS[0], color: '#3fa55b', says: 'new look?' }, { says: 'yes, just got it' }, { who: CHATTERS[1], color: '#c2569b', says: 'looks so good on you' }];
</script>

<div class="box" class:large>
  <article class="tile" aria-label={label}>
    <a class="hit" href="/shop?item={encodeURIComponent(item.id)}" aria-haspopup="dialog" data-item={item.id} aria-label="Try on {label}"
      onclick={(e) => { if (e.metaKey || e.ctrlKey || e.shiftKey || e.button) return; e.preventDefault(); onopen(item); }}>
      <ItemArt badges={item.badges} paints={item.paints} {name} large={big} dim={item.stockLeft === 0} />
      <span class="foot" class:more={!!days}>
        <span class="chip try"><Icon name="eye" size={14} /><span>Try it on</span></span>
        {#if days}<span class="chip days"><Icon name="calendar" size={14} /><span>+ {days}</span></span>{/if}
      </span>
    </a>
    <div class="side">
      <div class="text">
        <h3 title={label}><bdi>{label}</bdi></h3>
        <p class="what">{contentsLine(item)}</p>
        {#if large && item.description}<p class="desc">{clean(item.description)}</p>{/if}
        <ItemTags {item} />
      </div>
      {#if large}
        <div class="chat" aria-hidden="true">
          {#each CHAT as l, n (n)}
            <p>{#if l.who}<PaintedName name={l.who} color={l.color} paint={null} badge={null} font={null} />{:else}<PaintedName {name} {paint} {badge} font={mine?.fontId} color={mine?.nameColor} />{/if}<span>: {l.says}</span></p>
          {/each}
        </div>
      {/if}
      <div class="pay">
        <p class="price">{price(item.priceCents, item.currency)}</p>
        <div class="row">
          <BuyButton {item} {signedIn} />
          <QuickButton {item} {signedIn} kind="cart" />
          {#if !item.owned}<QuickButton {item} {signedIn} kind="gift" />{/if}
        </div>
      </div>
    </div>
  </article>
</div>

<style>
  h3, p { margin: 0; }
  .box { container-type: inline-size; display: grid; min-width: 0; min-height: 100%; }
  .large { --pic: 290px; }
  /* The picture takes the height that is left, the text what it needs. Only the picture is clipped: tooltips reach past the tile. */
  .tile { display: grid; grid-template-columns: minmax(0, 1fr); grid-template-rows: minmax(var(--pic, 180px), 1fr) auto; min-width: 0; border: 1px solid var(--border); border-radius: var(--radius-card); background: var(--surface); transition: border-color var(--fast); }
  .hit { position: relative; display: block; min-width: 0; overflow: hidden; border-radius: calc(var(--radius-card) - 1px) calc(var(--radius-card) - 1px) 0 0; color: var(--text); text-decoration: none; }
  .hit:focus-visible { outline-offset: -3px; }
  .hit > :global(.art) { position: absolute; inset: 0; padding-bottom: 46px; }
  /* Under the picture's middle, in room of its own: never over the item. */
  .foot { position: absolute; inset: auto 12px 10px; display: flex; justify-content: space-between; gap: 8px; }
  .chip { display: inline-flex; align-items: center; gap: 6px; height: 28px; min-width: 0; padding: 0 10px; border-radius: var(--radius-btn); background: var(--bg); color: var(--muted); font-size: var(--t-fine); font-weight: 600; white-space: nowrap; transition: color var(--fast); }
  .chip > span { overflow: hidden; text-overflow: ellipsis; }
  .try { flex: none; }
  .days { color: var(--text); }
  .days :global(svg) { flex: none; color: var(--accent-text); }
  .side { display: grid; align-content: space-between; gap: 12px; min-width: 0; padding: 14px 16px 16px; }
  .text { min-width: 0; }
  h3 { font-size: var(--t-ui); font-weight: 600; line-height: 1.35; overflow-wrap: anywhere; }
  .what { font-size: var(--t-small); line-height: 1.4; color: var(--muted); }
  .desc { display: -webkit-box; margin-top: 10px; overflow: hidden; -webkit-box-orient: vertical; -webkit-line-clamp: 4; line-clamp: 4; font-size: var(--t-small); line-height: 1.5; color: var(--muted); overflow-wrap: anywhere; }
  .pay { display: flex; flex-wrap: wrap; align-items: center; gap: 8px 14px; }
  .price { font-family: var(--font-mono); font-size: var(--t-ui); font-weight: 600; font-variant-numeric: tabular-nums; white-space: nowrap; }
  .row { flex: 1 1 140px; display: flex; gap: 8px; min-width: 0; }
  .row :global(.ib.in) { color: var(--accent-text); }
  .chat { display: none; gap: 6px; min-width: 0; padding: 14px 16px; overflow: hidden; border: 1px solid var(--border); border-radius: var(--radius-btn); background: var(--bg); }
  .chat p { display: flex; align-items: center; height: 22px; font-size: 14px; font-weight: 700; white-space: nowrap; }
  .chat p > span:last-child { font-weight: 400; }
  .large h3 { font-size: clamp(20px, 3.4cqi, 30px); line-height: 1.15; letter-spacing: -.03em; text-wrap: balance; }
  .large .what { margin-top: 4px; font-size: var(--t-ui); }
  .large .side { padding: 20px 24px 24px; }
  .large .price { font-size: 20px; }

  /* A narrow place: one line each for the name and what it is, so neighbours stay level. */
  @container (max-width: 229.98px) {
    .side { padding: 10px 10px 12px; }
    h3, .what { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
    .row { flex-basis: 100%; }
    .row > :global(.ib) { display: none; }
  }
  @container (max-width: 139.98px) {
    .foot { inset-inline: 8px; }
    .try > span { display: none; }
    .chip { padding: 0 7px; }
  }
  /* Both don't fit: the eye alone still says it can be tried on. */
  @container (max-width: 299.98px) { .more .try > span { display: none; } }
  /* A wide place: the picture beside the text. */
  @container (min-width: 720px) {
    .tile { grid-template: minmax(0, 1fr) / minmax(0, 1.5fr) minmax(300px, 1fr); }
    .hit { min-height: var(--pic, 180px); border-radius: calc(var(--radius-card) - 1px) 0 0 calc(var(--radius-card) - 1px); }
    .side { grid-template-rows: auto 1fr auto; align-content: stretch; border-left: 1px solid var(--border); }
    .chat { display: grid; align-self: end; }
    .pay { grid-row: 3; }
    .pay .price { flex: 1 0 100%; }
  }
  @media (hover: hover) {
    .tile:has(.hit:hover) { border-color: var(--border-strong); }
    .hit:hover .try { color: var(--text); }
    .hit:hover :global(.in) { transform: scale(1.04); }
  }
</style>
