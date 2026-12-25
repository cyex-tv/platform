<script lang="ts">
  // A user's name drawn in their paint, with their badge before it, wherever a name appears
  // (profile, account menu, editors, admin, channel pages). The name stays real text: copyable,
  // read by screen readers as the name, isolated in <bdi>. Without a paint it is plain text in the
  // surrounding colour. Image paints draw the smallest picture file that is sharp at the size the
  // name is drawn (its font size, its length and the screen's pixel ratio; measured once after
  // mount and again when the window settles): the still frame first, the animation once it has
  // loaded and while the name is on screen; under reduced motion the still only.
  // A name without a paint (platform rule) is drawn in the account's role colour (`color`, the
  // API's `nameColor`), nudged per theme to stay readable, or in the text colour for a plain user:
  // never in the colour of what surrounds it (a link, a muted line).
  // With `accountId` the name finds its own look (paint, badge, role colour) in the shared looks
  // store and asks for it once; `paint`, `badge` and `color` given by the caller win.
  // `font` is the account's name font (ADR 0094, ./name-font); the paint is drawn over it as usual.
  //   <PaintedName name={who.displayName} paint={look.paint} font={look.fontId} badge={look.badge} />
  //   <PaintedName accountId={owner.id} name={owner.displayName} />
  import { clean } from '$lib/format';
  import BadgeIcon from './BadgeIcon.svelte';
  import { paintFileUrl, paintFloor, paintStyle, type PaintLike } from './paint';
  import { playback } from './anim.svelte';
  import { reduced } from './reduced.svelte';
  import { fitOfText } from './paintFile';
  import { display } from '$lib/dpr.svelte';
  import { avifSupported } from '$lib/avif-support';
  import { looks, wantLooks, type Badge, type Look } from './store.svelte';
  import { nameInk } from './name-color';
  import { fontFits, fontOf, wantFont } from './name-font.svelte';

  type Props = {
    name: string;
    paint?: PaintLike | null;
    badge?: Pick<Badge, 'name' | 'tooltip' | 'image'> | null;
    /** The name font's ID; from the shared store like the paint when not given. */
    font?: string | null;
    /** The badge's size in px (18 in rows, bigger in a profile head). */
    badgeSize?: number;
    /** The name's font size in px, when the caller knows it (else it is read from the page). */
    size?: number;
    /** The role colour for a name without a paint (`#rrggbb`); none: the text colour. */
    color?: string | null;
    /** The account: its look comes from the shared store when paint, badge or color aren't given. */
    accountId?: string | null;
    class?: string;
  };
  let { name, paint: givenPaint, badge: givenBadge, font: givenFont, badgeSize = 18, size, color: givenColor, accountId = null, class: cls = '' }: Props = $props();

  // The account's look from the shared store (paint, badge and role colour).
  $effect(() => {
    if (accountId) wantLooks([accountId]);
  });
  const stored = $derived<Look | undefined>(accountId ? looks[accountId] : undefined);
  const paint = $derived(givenPaint !== undefined ? givenPaint : (stored?.paint ?? null));
  const badge = $derived(givenBadge !== undefined ? givenBadge : (stored?.badge ?? null));
  const fontId = $derived(givenFont !== undefined ? givenFont : (stored?.fontId ?? null));
  $effect(() => {
    if (fontId && fontFits(clean(name))) wantFont(fontId);
  });
  const family = $derived(fontOf(fontId, clean(name)));
  // Boxes that cut a long name (an ellipsis) would also cut the tails and swashes of a name font:
  // the one around the name keeps cutting, a little further out (`data-name-room`, styles below).
  $effect(() => {
    if (!family || !root) return;
    const boxes = [root, root.parentElement].filter((el): el is HTMLElement => !!el && getComputedStyle(el).textOverflow === 'ellipsis');
    for (const el of boxes) el.dataset.nameRoom = '';
    return () => { for (const el of boxes) delete el.dataset.nameRoom; };
  });
  const ink = $derived(nameInk(givenColor !== undefined ? givenColor : stored?.nameColor));

  // The font size the name is drawn at: read from the element (one style read, no layout), only
  // for image paints, which are the ones with files to pick from. 0 until mounted.
  let root = $state<HTMLElement>();
  let fontPx = $state(0);
  const picture = $derived(paint?.kind === 'IMAGE');
  $effect(() => {
    void display.epoch;
    void display.dpr;
    fontPx = picture && root ? Number.parseFloat(getComputedStyle(root).fontSize) || 0 : 0;
  });
  const fit = $derived(picture ? fitOfText(size ?? fontPx, [...name].length, display.dpr) : undefined);
  // Asked once, when the name is made: a resize or a pause never swaps a loaded file's format.
  const avif = avifSupported();
  // An animated picture draws its still frame first; its animation takes over once loaded and
  // while the name is on screen (see ./anim.svelte).
  const moving = $derived.by(() => {
    if (!paint || !picture || !paint.image?.animated || reduced.on) return null;
    const full = paintFileUrl(paint, false, fit, avif);
    return full && full !== paintFileUrl(paint, true, fit, avif) ? full : null;
  });
  const play = playback(() => root, () => moving);
  const style = $derived(paintStyle(paint, reduced.on || !play.url, undefined, fit, avif));
  // Where the paint is too close to the ground to read (pale on light, dark on dark): a hairline
  // outline in that theme only (see the styles). The paint itself is untouched.
  const floor = $derived(style ? paintFloor(paint) : null);
</script>

<span class="pn {cls}" bind:this={root}>
  {#if badge}<BadgeIcon {badge} size={badgeSize} />{/if}
  {#if floor}
    <span class="fl" class:l={floor !== 'dark'} class:d={floor !== 'light'}><bdi class="txt painted" class:fonted={!!family} {style} style:--nf={family} title={clean(name)}>{clean(name)}</bdi></span>
  {:else}
    <bdi class="txt" class:painted={!!style} class:plain={!style} class:role={!style && !!ink} class:fonted={!!family} style={style || undefined} style:--nf={family}
      style:--nc-d={!style && ink ? ink.dark : undefined} style:--nc-l={!style && ink ? ink.light : undefined} title={clean(name)}>{clean(name)}</bdi>
  {/if}
</span>

<style>
  .pn { display: inline-flex; align-items: center; gap: .35em; min-width: 0; max-width: 100%; vertical-align: bottom; }
  /* A link around a name draws its own underline on the name: an inline-flex box would drop it. */
  .pn, .fl, .txt { text-decoration: inherit; }
  .fl { display: inline-flex; min-width: 0; max-width: 100%; }
  /* Readability floor: a soft dark halo in the light theme, a light one in the dark theme, drawn
     over the paint's own shadows (it filters the finished name). Stronger with prefers-contrast. */
  :global([data-theme='light']) .fl.l { filter: drop-shadow(0 0 .5px rgb(0 0 0 / .55)); }
  :global(:root:not([data-theme='light'])) .fl.d { filter: drop-shadow(0 0 .5px rgb(255 255 255 / .55)); }
  @media (prefers-contrast: more) {
    :global([data-theme='light']) .fl.l { filter: drop-shadow(0 0 .6px rgb(0 0 0 / .95)) drop-shadow(0 0 .6px rgb(0 0 0 / .95)); }
    :global(:root:not([data-theme='light'])) .fl.d { filter: drop-shadow(0 0 .6px rgb(255 255 255 / .95)) drop-shadow(0 0 .6px rgb(255 255 255 / .95)); }
  }
  .txt { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  /* No paint: the role colour for this theme, else the text colour (not the surrounding colour). */
  .plain { color: var(--text); }
  .role { color: var(--nc-d); }
  :global([data-theme='light']) .role { color: var(--nc-l); }
  :global([data-theme='light'] [data-theme='dark']) .role, :global([data-theme='dark']) .role { color: var(--nc-d); }
  :global([data-theme='dark'] [data-theme='light']) .role { color: var(--nc-l); }
  /* Room for drop shadows and descenders inside the clipped box. */
  .painted { padding: 0 .08em; margin: 0 -.08em; }
  /* A name font: one weight, nothing faked. Its letters reach further than the line and past the
     name's ends, so the box that clips (and that the paint fills) is bigger than the space it takes. */
  .fonted { font-family: var(--nf), sans-serif; font-weight: 400; font-style: normal; font-synthesis: none; letter-spacing: 0; text-transform: none;
    padding: .3em .34em; margin: -.3em -.34em; }
  :global([data-name-room]) { min-width: 0; overflow: clip !important; overflow-clip-margin: .4em; }
  @media (forced-colors: active) { .fl { filter: none !important; } .painted { background: none !important; -webkit-text-fill-color: CanvasText !important; filter: none !important; } }
</style>
