<script lang="ts">
  // The preview of one badge, paint or name font (ADR 0052, 0094), shared by every place that shows one: a profile's
  // name and badge, the Cosmetics tab's tiles and the picker. A pop-up (the site's one modal
  // Dialog, in the middle of the window), with only what is worth looking at:
  //   - a large render: the paint on the account's name, or the badge at a size that is sharp (the
  //     badge's own original picture, enlarged in whole steps for small pixel art);
  //   - the cosmetic's original name as the title, and for a locked one a short line saying why;
  //   - the name on a dark and a light chat ground, as it reads in chat;
  //   - the shop item that sells it, only when one does (asked for once, the first time it opens).
  // Escape, a click outside or Close close it, and focus goes back to what opened it. The caller
  // gives the trigger (a button: spread the props on it) and may open it from code (`bind:open`):
  // a press and hold, or Shift+Enter, on a tile.
  import type { Snippet } from 'svelte';
  import Dialog from '$lib/components/Dialog.svelte';
  import { badgeName } from '$lib/cosmetics/site-name.svelte';
  import Icon from '$lib/components/Icon.svelte';
  import { clean } from '$lib/format';
  import BadgeOriginal from './BadgeOriginal.svelte';
  import PaintedName from './PaintedName.svelte';
  import { shopItemFor } from './preview';
  import { loadShop, shop } from './shop-lookup.svelte';
  import Sample from '$lib/shop/Sample.svelte';
  import { looks, type Badge, type NameFont, type Paint } from './store.svelte';

  type Props = {
    kind: 'paint' | 'badge' | 'font';
    /** The paint; for a font, the one the name wears with it. */
    paint?: Paint | null;
    badge?: Badge | null;
    font?: NameFont | null;
    /** The account's display name: the paint is drawn on it. */
    name: string;
    /** Whose name it is: a font preview without a paint takes their role colour. */
    accountId?: string | null;
    /** It can't be worn until a subscription runs. */
    locked?: boolean;
    open?: boolean;
    /** Kept for callers; a pop-up sits in the middle of the window whatever it is. */
    align?: 'start' | 'end';
    onclose?: () => void;
    trigger: Snippet<[Record<string | symbol, unknown>]>;
  };
  let { kind, paint = null, badge = null, font = null, name, accountId = null, locked = false, open = $bindable(false), onclose, trigger }: Props = $props();

  const cosmetic = $derived(kind === 'paint' ? paint : kind === 'font' ? font : badge);
  const shown = $derived(kind === 'badge' && badge ? badgeName(badge) : (cosmetic?.name ?? ''));
  const word = $derived(kind === 'paint' ? 'Paint' : kind === 'font' ? 'Name font' : 'Badge');
  const sale = $derived(cosmetic && shop.items ? shopItemFor(shop.items, kind, cosmetic.id) : null);
  const who = $derived(clean(name));
  const color = $derived(kind === 'font' && accountId ? (looks[accountId]?.nameColor ?? null) : null);
  let dlg = $state<Dialog>();

  // `open` from either side: the trigger, a hold or Shift+Enter set it; the dialog closing clears it.
  $effect(() => {
    if (!dlg) return;
    if (open && !dlg.isOpen()) {
      void loadShop();
      dlg.open();
    } else if (!open && dlg.isOpen()) dlg.close();
  });
  const triggerProps = $derived({ 'aria-haspopup': 'dialog', 'aria-expanded': open, onclick: () => (open = true) });
  function closed() {
    open = false;
    onclose?.();
  }
</script>

<!-- No space between the two: the trigger may sit in a sentence, right before a comma. -->
{@render trigger(triggerProps)}<Dialog bind:this={dlg} class="cos-pv" label="{word} preview" onclose={closed}>
  {#snippet heading()}<span class="sr-only">{word} preview: </span><bdi>{cosmetic ? clean(shown) : ''}</bdi>{/snippet}
  {#if cosmetic}
    <div class="stage" class:art={kind === 'badge'} aria-hidden="true">
      {#if kind !== 'badge'}
        <span class="big"><PaintedName name={who} {paint} {color} font={font?.id} size={52} /></span>
      {:else if badge}
        <span class="pic"><BadgeOriginal {badge} /></span>
      {/if}
    </div>
    {#if locked}<p class="lk"><Icon name="lock" size={13} />Needs a running subscription.</p>{/if}
    <div class="grounds">
      <Sample name={who} {paint} {badge} {color} font={font?.id} theme="dark" line tag="" label="{clean(shown)} on a dark chat" />
      <Sample name={who} {paint} {badge} {color} font={font?.id} theme="light" line tag="" label="{clean(shown)} on a light chat" />
    </div>
  {/if}
  {#snippet footer()}
    {#if sale}
      <a class="shop-link" href={sale.href} onclick={() => (open = false)}><Icon name="shopping-bag" size={15} /><span class="t">In the shop: <bdi>{sale.name}</bdi></span><span class="p">{sale.price}</span></a>
    {/if}
    <button class="ui-btn secondary" type="button" onclick={() => (open = false)}>Close</button>
  {/snippet}
</Dialog>

<style>
  p { margin: 0; }
  :global(.ui-dialog.cos-pv) { width: min(560px, calc(100vw - 24px)); }
  /* The preview fades in and out without the dialogs' scale: a cosmetic that grows into place reads as a bounce. */
  :global(.ui-dialog.cos-pv), :global(.ui-dialog.cos-pv[open]) { scale: 1; }
  /* The render: a fixed-height stage, so nothing under it moves whichever cosmetic it holds. */
  .stage { display: grid; place-items: center; height: 220px; padding: 16px; overflow: hidden; background: var(--bg); border: 1px solid var(--border); border-radius: var(--radius); }
  .big { max-width: 100%; font-size: 52px; font-weight: 700; line-height: 1.2; letter-spacing: -.02em; text-align: center; overflow-wrap: anywhere; }
  .big :global(.pn) { max-width: 100%; }
  /* A badge: its own picture, as big as the stage allows (small pixel art in whole steps, crisp). */
  .pic { display: grid; place-items: center; width: 100%; height: 100%; }
  .pic :global(.orig) { width: auto; height: 160px; max-width: 100%; max-height: 160px; aspect-ratio: 1; object-fit: contain; }
  .lk { display: flex; align-items: center; gap: 6px; font-size: var(--t-small); color: var(--muted); }
  .grounds { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); border: 1px solid var(--border); border-radius: var(--radius); overflow: hidden; }
  .grounds :global(.sample) { min-height: 52px; padding: 0 12px; }
  .grounds :global(.chatline) { font-size: 15px; }
  .grounds :global(.sample + .sample) { border-left: 1px solid var(--border); }
  .grounds :global(.msg) { display: none; }
  .shop-link { display: flex; align-items: center; gap: 8px; flex: 1 1 auto; min-width: 0; min-height: 32px; padding: 0 10px; border: 1px solid var(--border-strong); border-radius: var(--radius);
    color: var(--text); font-size: var(--t-fine); font-weight: 600; text-decoration: none; }
  .shop-link .t { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .shop-link .p { flex: none; color: var(--muted); font-variant-numeric: tabular-nums; }
  .shop-link > :global(svg) { flex: none; color: var(--dim); }
  .shop-link:focus-visible { outline: 2px solid var(--focus-ring); outline-offset: 2px; }
  @media (hover: hover) { .shop-link:hover { background: var(--surface-hover); } }
  @media (max-width: 479.98px) {
    .stage { height: 160px; }
    .big { font-size: 36px; }
    .grounds { grid-template-columns: minmax(0, 1fr); }
    .grounds :global(.sample + .sample) { border-left: 0; border-top: 1px solid var(--border); }
  }
</style>
