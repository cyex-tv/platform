<script lang="ts">
  // The preview of one badge or paint (ADR 0052), shared by every place that shows one: a profile's
  // name and badge, the Cosmetics tab's tiles and the picker. A Popover anchored to what was
  // clicked on desktop and a bottom sheet on phones (the Popover's own `sheet`), with:
  //   - a large render: the paint on the account's name at 34px, or the badge at a size that is
  //     sharp (the badge's own original picture, enlarged in whole steps for small pixel art);
  //   - the cosmetic's original name and what kind it is;
  //   - how the account has it, only as far as the viewer may know: the public view says that it is
  //     worn (it is drawn on the name everywhere) and nothing about what else the account owns;
  //     whoever manages the account (the owner, an editor with PROFILE) also sees owned-not-worn,
  //     locked and reward states, which their own picker already lists;
  //   - the name on a dark and a light chat ground, as it reads in chat;
  //   - the shop item that sells it, when one does (asked for once; the row keeps its height).
  // The caller gives the trigger (a button, or a tile that anchors the panel) and may open it from
  // code (`bind:open`): a press and hold, or Shift+Enter, on a tile.
  import type { Snippet } from 'svelte';
  import Icon from '$lib/components/Icon.svelte';
  import Popover from '$lib/components/Popover.svelte';
  import { clean } from '$lib/format';
  import BadgeOriginal from './BadgeOriginal.svelte';
  import PaintedName from './PaintedName.svelte';
  import { facts, kindLine, shopItemFor, type FactInput } from './preview';
  import { loadShop, shop } from './shop-lookup.svelte';
  import Sample from '$lib/shop/Sample.svelte';
  import type { Badge, Paint } from './store.svelte';

  type Props = {
    kind: 'paint' | 'badge';
    paint?: Paint | null;
    badge?: Badge | null;
    /** The account's display name: the paint is drawn on it. */
    name: string;
    /** Your own profile. */
    mine?: boolean;
    how: FactInput['how'];
    locked?: boolean;
    reward?: boolean;
    open?: boolean;
    align?: 'start' | 'end';
    onclose?: () => void;
    trigger: Snippet<[Record<string | symbol, unknown>]>;
  };
  let { kind, paint = null, badge = null, name, mine = false, how, locked = false, reward = false, open = $bindable(false), align = 'start', onclose, trigger }: Props = $props();

  const cosmetic = $derived(kind === 'paint' ? paint : badge);
  const title = $derived(kind === 'paint' ? 'Paint preview' : 'Badge preview');
  const rows = $derived(
    cosmetic ? facts({ kind, owner: name, mine, how, locked, reward, requiresSubscription: cosmetic.requiresSubscription }) : [],
  );
  const sale = $derived(cosmetic && shop.items ? shopItemFor(shop.items, kind, cosmetic.id) : null);
  // The shop is asked for once, the first time a preview opens.
  $effect(() => {
    if (open) void loadShop();
  });
  const who = $derived(clean(name));
</script>

<Popover label={title} bind:open {align} sheet width="344px" {onclose} {trigger}>
  {#snippet head()}
    <h2 class="hd">{title}</h2>
    <button class="x" type="button" aria-label="Close preview" onclick={() => (open = false)}><Icon name="x" size={16} /></button>
  {/snippet}
  {#if cosmetic}
    <div class="pv">
      <div class="stage" class:art={kind === 'badge'} aria-hidden="true">
        {#if kind === 'paint'}
          <span class="big"><PaintedName name={who} {paint} size={34} /></span>
        {:else if badge}
          <span class="pic"><BadgeOriginal {badge} /></span>
        {/if}
      </div>
      <div class="id">
        <p class="nm"><bdi>{clean(cosmetic.name)}</bdi></p>
        <p class="kd">{kindLine(kind, paint?.kind)}</p>
      </div>
      <dl class="facts">
        {#each rows as r (r.label)}
          <div class="row"><dt>{r.label}</dt><dd>{r.value}</dd></div>
        {/each}
      </dl>
      <div class="grounds">
        <Sample name={who} {paint} {badge} theme="dark" line tag="" label="{clean(cosmetic.name)} on a dark chat" />
        <Sample name={who} {paint} {badge} theme="light" line tag="" label="{clean(cosmetic.name)} on a light chat" />
      </div>
      <div class="shop">
        {#if sale}
          <a class="shop-link" href={sale.href} onclick={() => (open = false)}><Icon name="shopping-bag" size={15} /><span class="t">In the shop: <bdi>{sale.name}</bdi></span><span class="p">{sale.price}</span></a>
        {:else if shop.items}
          <p class="note"><Icon name="shopping-bag" size={15} />Not in the shop right now</p>
        {:else if shop.failed}
          <p class="note"><Icon name="shopping-bag" size={15} />Couldn’t check the shop</p>
        {:else}
          <span class="ui-skeleton sk" aria-hidden="true"></span>
        {/if}
      </div>
    </div>
  {/if}
</Popover>

<style>
  p, h2, dl, dd { margin: 0; }
  .hd { font-size: var(--t-small); font-weight: 600; margin-right: auto; }
  .x { display: inline-grid; place-items: center; width: 32px; height: 32px; padding: 0; border: 0; border-radius: var(--radius); background: none; color: var(--muted); cursor: pointer; position: relative; }
  .x::after { content: ''; position: absolute; inset: -4px; }
  .x:active { opacity: .6; transition: none; }
  @media (hover: hover) { .x:hover { background: var(--surface-hover); color: var(--text); } }
  .x:focus-visible { outline: 2px solid var(--focus-ring); outline-offset: 2px; }
  .pv { display: grid; gap: 12px; min-width: 0; padding: 4px; }
  /* The render: a fixed-height stage, so nothing under it moves whichever cosmetic it holds. */
  .stage { display: grid; place-items: center; height: 148px; padding: 12px; overflow: hidden; background: var(--bg); border: 1px solid var(--border); border-radius: var(--radius); }
  .big { max-width: 100%; font-size: 34px; font-weight: 700; line-height: 1.25; letter-spacing: -.015em; text-align: center; overflow-wrap: anywhere; }
  .big :global(.pn) { max-width: 100%; }
  /* A badge: its own picture, as big as the stage allows (small pixel art in whole steps, crisp). */
  .pic { display: grid; place-items: center; width: 100%; height: 100%; }
  .pic :global(.orig) { width: auto; height: 124px; max-width: 100%; max-height: 124px; aspect-ratio: 1; object-fit: contain; }
  .id { display: grid; gap: 2px; min-width: 0; }
  .nm { font-size: var(--t-ui); font-weight: 700; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .kd { font-size: var(--t-fine); color: var(--muted); }
  .facts { display: grid; gap: 6px; }
  .row { display: grid; grid-template-columns: 64px minmax(0, 1fr); gap: 10px; font-size: var(--t-fine); line-height: 1.4; }
  dt { font-size: var(--t-label); font-weight: 700; letter-spacing: .06em; text-transform: uppercase; color: var(--dim); padding-top: 1px; }
  dd { color: var(--text); overflow-wrap: anywhere; }
  .grounds { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); border: 1px solid var(--border); border-radius: var(--radius); overflow: hidden; }
  .grounds :global(.sample) { min-height: 40px; padding: 0 10px; }
  .grounds :global(.sample + .sample) { border-left: 1px solid var(--border); }
  .grounds :global(.msg) { display: none; }
  .shop { min-height: 36px; display: flex; align-items: center; }
  .shop-link { display: flex; align-items: center; gap: 8px; width: 100%; min-height: 36px; padding: 0 10px; border: 1px solid var(--border-strong); border-radius: var(--radius);
    color: var(--text); font-size: var(--t-fine); font-weight: 600; text-decoration: none; position: relative; }
  .shop-link::after { content: ''; position: absolute; inset: -4px 0; }
  .shop-link .t { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .shop-link .p { flex: none; color: var(--muted); font-variant-numeric: tabular-nums; }
  .shop-link > :global(svg) { flex: none; color: var(--dim); }
  .shop-link:focus-visible { outline: 2px solid var(--focus-ring); outline-offset: 2px; }
  @media (hover: hover) { .shop-link:hover { background: var(--surface-hover); } }
  .note { display: flex; align-items: center; gap: 8px; font-size: var(--t-fine); color: var(--dim); }
  .note > :global(svg) { flex: none; }
  .sk { display: block; width: 100%; height: 36px; border-radius: var(--radius); }
  @media (max-width: 719.98px) { .row { grid-template-columns: 72px minmax(0, 1fr); } }
</style>
