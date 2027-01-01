<script lang="ts">
  // The shop's featured item, across the top: the first item of the order staff arranged, large on
  // your own name, with its price, the way into the try-on (the item's pop-up, where it is bought),
  // the cart and the gift, and how it looks in a chat. The next ones wait as small pictures: press one
  // to put it on the stage. The texts of all of them share one place, so changing never moves a thing.
  import Icon from '$lib/components/Icon.svelte';
  import PaintedName from '$lib/cosmetics/PaintedName.svelte';
  import { looks } from '$lib/cosmetics/store.svelte';
  import { clean } from '$lib/format';
  import type { ShopItemFieldsFragment } from '$lib/gql/graphql';
  import { session } from '$lib/tool/session.svelte';
  import ItemArt from './ItemArt.svelte';
  import ItemTags from './ItemTags.svelte';
  import ItemThumb from './ItemThumb.svelte';
  import QuickButton from './QuickButton.svelte';
  import { contentsLine, daysLine, price } from './shop';

  type Props = { items: ShopItemFieldsFragment[]; name: string; signedIn: boolean; onopen: (item: ShopItemFieldsFragment) => void };
  let { items, name, signedIn, onopen }: Props = $props();

  const list = $derived(items.slice(0, 4));
  let picked = $state<string | null>(null);
  const item = $derived(list.find((i) => i.id === picked) ?? list[0]);
  const mine = $derived(session.me ? looks[session.me.id] : undefined);
  const badge = $derived(item.badges[0] ?? mine?.badge ?? null);
  const paint = $derived(item.paints[0] ?? mine?.paint ?? null);

  // Made-up people (never real ones), in colours a chat would give them.
  const CHAT = [{ who: 'quietoak', color: '#3fa55b', says: 'new look?' }, { says: 'yes, just got it' }, { who: 'nora_byte', color: '#c2569b', says: 'looks so good on you' }];
</script>

<section class="featured" aria-labelledby="featured-h">
  <div class="stage">
    <ItemTags {item} />
    <ItemArt badges={item.badges} paints={item.paints} days={daysLine(item)} {name} large dim={item.stockLeft === 0} />
  </div>
  <div class="side">
    <div>
      <div class="texts">
        {#each list as i (i.id)}
          {@const on = i.id === item.id}
          <div class="text" class:off={!on} aria-hidden={on ? undefined : 'true'}>
            <h2 id={on ? 'featured-h' : undefined}><bdi>{clean(i.name)}</bdi></h2>
            <p class="what">{contentsLine(i)}</p>
            <p class="price">{price(i.priceCents, i.currency)}</p>
          </div>
        {/each}
      </div>
      <div class="row">
        <a class="btn btn-primary go" href="/shop?item={encodeURIComponent(item.id)}" aria-haspopup="dialog"
          onclick={(e) => { if (e.metaKey || e.ctrlKey || e.shiftKey || e.button) return; e.preventDefault(); onopen(item); }}>Try it on</a>
        <QuickButton {item} {signedIn} kind="cart" />
        <QuickButton {item} {signedIn} kind="gift" />
      </div>
      {#if !signedIn}<p class="own"><a href="/signin?back={encodeURIComponent('/shop')}">Sign in</a> to see it on your own name.</p>{/if}
    </div>
    <div class="end">
      <div class="chat" aria-hidden="true">
        {#each CHAT as l, n (n)}
          <p>{#if l.who}<PaintedName name={l.who} color={l.color} paint={null} badge={null} font={null} />{:else}<PaintedName {name} {paint} {badge} font={mine?.fontId} color={mine?.nameColor} />{/if}<span>: {l.says}</span></p>
        {/each}
      </div>
      {#if list.length > 1}
        <div class="thumbs" role="group" aria-label="Featured items">
          {#each list as i (i.id)}
            <button type="button" aria-pressed={i.id === item.id} aria-label={clean(i.name)} onclick={() => (picked = i.id)}><ItemThumb badges={i.badges} paints={i.paints} size={38} /></button>
          {/each}
        </div>
      {/if}
    </div>
  </div>
</section>

<style>
  h2, p { margin: 0; }
  .featured { display: grid; grid-template-columns: minmax(0, 1.7fr) minmax(320px, 1fr); min-height: 480px; border: 1px solid var(--border); border-radius: var(--radius-card); background: var(--surface); }
  .stage { position: relative; min-width: 0; overflow: hidden; border-radius: calc(var(--radius-card) - 1px) 0 0 calc(var(--radius-card) - 1px); }
  .side { display: grid; align-content: space-between; gap: 28px; min-width: 0; padding: 32px; border-left: 1px solid var(--border); }
  .texts { display: grid; }
  .text { grid-area: 1 / 1; min-width: 0; }
  .text.off { visibility: hidden; }
  h2 { font-size: clamp(30px, 2.6vw, 44px); font-weight: 600; line-height: 1.05; letter-spacing: -.04em; overflow-wrap: anywhere; text-wrap: balance; }
  .what { margin-top: 10px; font-size: var(--t-ui); color: var(--muted); }
  .price { margin-top: 14px; font-family: var(--font-mono); font-size: 22px; font-weight: 600; font-variant-numeric: tabular-nums; }
  .row { display: flex; gap: 8px; margin-top: 22px; }
  .go { flex: 1; justify-content: center; }
  .row :global(.ib) { width: 48px; height: 48px; }
  .row :global(.ib.in) { color: var(--accent-text); }
  .own { margin-top: 12px; font-size: var(--t-small); color: var(--muted); }
  .own a { color: var(--text); text-decoration: underline; text-decoration-color: var(--border-strong); text-underline-offset: 2px; }
  .end { display: grid; gap: 16px; min-width: 0; }
  .chat { display: grid; gap: 6px; min-width: 0; padding: 14px 16px; overflow: hidden; border: 1px solid var(--border); border-radius: var(--radius-btn); background: var(--bg); }
  .chat p { display: flex; align-items: center; height: 22px; font-size: 14px; font-weight: 700; white-space: nowrap; }
  .chat p > span:last-child { font-weight: 400; }
  .thumbs { display: grid; grid-template-columns: repeat(4, minmax(0, 1fr)); gap: 8px; }
  .thumbs button { display: grid; place-items: center; height: 64px; padding: 0; border: 1px solid var(--border); border-radius: var(--radius-btn); background: var(--bg); color: var(--text); cursor: pointer; transition: background-color var(--fast), border-color var(--fast); }
  /* The one on the stage: a fill and an even ring. */
  .thumbs button[aria-pressed='true'] { background: var(--accent-dim); border-color: var(--text); }
  @media (hover: hover) { .thumbs button:hover:not([aria-pressed='true']) { background: var(--row-hover); } }
  @media (forced-colors: active) { .thumbs button[aria-pressed='true'] { border-color: Highlight; } }
  @media (max-width: 899.98px) {
    .featured { grid-template-columns: minmax(0, 1fr); min-height: 0; }
    .stage { height: 340px; border-radius: calc(var(--radius-card) - 1px) calc(var(--radius-card) - 1px) 0 0; }
    .side { padding: 20px 16px 16px; border-left: 0; border-top: 1px solid var(--border); }
  }
</style>
