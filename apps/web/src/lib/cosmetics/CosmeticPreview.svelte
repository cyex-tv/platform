<script lang="ts">
  // The preview of one badge or paint (ADR 0052), shared by every place that shows one: a profile's
  // name and badge, the Cosmetics tab's tiles and the picker. A Popover anchored to what was
  // clicked on desktop and a bottom sheet on phones (the Popover's own `sheet`), with only what is
  // worth looking at:
  //   - a large render: the paint on the account's name, or the badge at a size that is sharp (the
  //     badge's own original picture, enlarged in whole steps for small pixel art);
  //   - the cosmetic's original name, and for a locked one a short line saying why it is locked;
  //   - the name on a dark and a light chat ground, as it reads in chat;
  //   - the shop item that sells it, only when one does (asked for once, the first time it opens).
  // No title row: Escape and a click outside close it. The caller gives the trigger (a button, or
  // a tile that anchors the panel) and may open it from code (`bind:open`): a press and hold, or
  // Shift+Enter, on a tile.
  import type { Snippet } from 'svelte';
  import Icon from '$lib/components/Icon.svelte';
  import Popover from '$lib/components/Popover.svelte';
  import { clean } from '$lib/format';
  import BadgeOriginal from './BadgeOriginal.svelte';
  import PaintedName from './PaintedName.svelte';
  import { shopItemFor } from './preview';
  import { loadShop, shop } from './shop-lookup.svelte';
  import Sample from '$lib/shop/Sample.svelte';
  import type { Badge, Paint } from './store.svelte';

  type Props = {
    kind: 'paint' | 'badge';
    paint?: Paint | null;
    badge?: Badge | null;
    /** The account's display name: the paint is drawn on it. */
    name: string;
    /** It can't be worn until a subscription runs. */
    locked?: boolean;
    open?: boolean;
    align?: 'start' | 'end';
    onclose?: () => void;
    trigger: Snippet<[Record<string | symbol, unknown>]>;
  };
  let { kind, paint = null, badge = null, name, locked = false, open = $bindable(false), align = 'start', onclose, trigger }: Props = $props();

  const cosmetic = $derived(kind === 'paint' ? paint : badge);
  // The accessible name of the panel, and the phone sheet's title.
  const title = $derived(kind === 'paint' ? 'Paint preview' : 'Badge preview');
  const sale = $derived(cosmetic && shop.items ? shopItemFor(shop.items, kind, cosmetic.id) : null);
  // The shop is asked for once, the first time a preview opens.
  $effect(() => {
    if (open) void loadShop();
  });
  const who = $derived(clean(name));
</script>

<Popover label={title} bind:open {align} sheet width="300px" {onclose} {trigger}>
  {#if cosmetic}
    <div class="pv">
      <div class="stage" class:art={kind === 'badge'} aria-hidden="true">
        {#if kind === 'paint'}
          <span class="big"><PaintedName name={who} {paint} size={30} /></span>
        {:else if badge}
          <span class="pic"><BadgeOriginal {badge} /></span>
        {/if}
      </div>
      <div class="id">
        <p class="nm"><bdi>{clean(cosmetic.name)}</bdi></p>
        {#if locked}<p class="lk">Needs a running subscription.</p>{/if}
      </div>
      <div class="grounds">
        <Sample name={who} {paint} {badge} theme="dark" line tag="" label="{clean(cosmetic.name)} on a dark chat" />
        <Sample name={who} {paint} {badge} theme="light" line tag="" label="{clean(cosmetic.name)} on a light chat" />
      </div>
      {#if sale}
        <a class="shop-link" href={sale.href} onclick={() => (open = false)}><Icon name="shopping-bag" size={15} /><span class="t">In the shop: <bdi>{sale.name}</bdi></span><span class="p">{sale.price}</span></a>
      {/if}
    </div>
  {/if}
</Popover>

<style>
  p { margin: 0; }
  .pv { display: grid; gap: 10px; min-width: 0; padding: 2px; }
  /* The render: a fixed-height stage, so nothing under it moves whichever cosmetic it holds. */
  .stage { display: grid; place-items: center; height: 120px; padding: 8px; overflow: hidden; background: var(--bg); border: 1px solid var(--border); border-radius: var(--radius); }
  .big { max-width: 100%; font-size: 30px; font-weight: 700; line-height: 1.25; letter-spacing: -.015em; text-align: center; overflow-wrap: anywhere; }
  .big :global(.pn) { max-width: 100%; }
  /* A badge: its own picture, as big as the stage allows (small pixel art in whole steps, crisp). */
  .pic { display: grid; place-items: center; width: 100%; height: 100%; }
  .pic :global(.orig) { width: auto; height: 96px; max-width: 100%; max-height: 96px; aspect-ratio: 1; object-fit: contain; }
  .id { display: grid; gap: 2px; min-width: 0; }
  .nm { font-size: var(--t-ui); font-weight: 700; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .lk { font-size: var(--t-fine); color: var(--muted); }
  .grounds { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); border: 1px solid var(--border); border-radius: var(--radius); overflow: hidden; }
  .grounds :global(.sample) { min-height: 36px; padding: 0 8px; }
  .grounds :global(.sample + .sample) { border-left: 1px solid var(--border); }
  .grounds :global(.msg) { display: none; }
  .shop-link { display: flex; align-items: center; gap: 8px; width: 100%; min-height: 36px; padding: 0 10px; border: 1px solid var(--border-strong); border-radius: var(--radius);
    color: var(--text); font-size: var(--t-fine); font-weight: 600; text-decoration: none; position: relative; }
  .shop-link::after { content: ''; position: absolute; inset: -4px 0; }
  .shop-link .t { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .shop-link .p { flex: none; color: var(--muted); font-variant-numeric: tabular-nums; }
  .shop-link > :global(svg) { flex: none; color: var(--dim); }
  .shop-link:focus-visible { outline: 2px solid var(--focus-ring); outline-offset: 2px; }
  @media (hover: hover) { .shop-link:hover { background: var(--surface-hover); } }
</style>
