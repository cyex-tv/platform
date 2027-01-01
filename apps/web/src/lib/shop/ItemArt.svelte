<script lang="ts">
  // An item drawn on the buyer's own name, for the shop's cards and its featured item, in the theme
  // the page is in. What the item is decides the picture: a paint is your name, large, in it; a badge
  // is the badge, large, with your name wearing it under it; a bundle is its badges in a row over your
  // name in each of its paints, and what doesn't fit is counted. The ground takes a little of the
  // paint's own colour (the API's, checked by paintColor), so items are told apart at a glance.
  // In a low or narrow place everything gets smaller together, so nothing is ever cut off.
  // What the item lacks comes from what you wear now. Decorative: the caller names the item.
  import BadgeIcon from '$lib/cosmetics/BadgeIcon.svelte';
  import PaintedName from '$lib/cosmetics/PaintedName.svelte';
  import { paintColor } from '$lib/cosmetics/paint';
  import { looks, wantLooks, type Badge, type Paint } from '$lib/cosmetics/store.svelte';
  import { session } from '$lib/tool/session.svelte';

  type Props = { badges: Badge[]; paints: Paint[]; name: string; large?: boolean; dim?: boolean };
  let { badges, paints, name, large = false, dim = false }: Props = $props();

  const MAX = 3;
  const bs = $derived(badges.slice(0, large ? 5 : MAX));
  const ps = $derived(paints.slice(0, MAX));
  const more = $derived(badges.length - bs.length + paints.length - ps.length);

  const me = $derived(session.me?.id ?? null);
  $effect(() => {
    if (me) wantLooks([me]);
  });
  const mine = $derived(me ? looks[me] : undefined);
  const color = $derived(mine?.nameColor ?? null);

  const px = $derived.by(() => {
    if (!ps.length) return large ? 136 : 72;
    if (bs.length > 1) return large ? 72 : 44;
    return large ? 88 : 48;
  });
  // The names: one gets the room there is, two or three share it.
  const size = $derived(large ? (ps.length > 1 ? 44 : 64) : ps.length > 1 ? 24 : 38);
  const gap = $derived(large ? 20 : 10);
  const lines = $derived(ps.length ? Array<number>(ps.length).fill(size) : [large ? 28 : 17]);
  // The height and the badges' width at full size, in px: what the place has to hold (`--u` in the styles).
  const tall = $derived((bs.length ? px + gap : 0) + lines.reduce((h, s) => h + s * 1.25 + gap, -gap) + (more > 0 ? 20 + gap : 0));
  const wide = $derived(Math.max(1, bs.length * (px + gap)));
  const tint = $derived(ps.length ? paintColor(ps[0]) : null);
</script>

<div class="art" class:large class:dim style:--c={tint} class:tinted={!!tint} style:--n={Math.max(6, [...name].length)} style:--tall={tall} style:--wide={wide} aria-hidden="true">
  <div class="in">
    {#if bs.length}
      <span class="badges" style:--px={px}>{#each bs as b (b.id)}<BadgeIcon badge={b} size={px} />{/each}</span>
    {/if}
    {#if ps.length}
      {#each ps as p (p.id)}
        <span class="nm" style:--s={size}><PaintedName {name} paint={p} badge={null} /></span>
      {/each}
    {:else}
      <span class="nm" style:--s={large ? 28 : 17}><PaintedName {name} paint={mine?.paint ?? null} badge={badges[0] ?? null} {color} badgeSize={large ? 28 : 18} /></span>
    {/if}
    {#if more > 0}<span class="more">and {more} more</span>{/if}
  </div>
</div>

<style>
  .art { container-type: size; display: grid; align-content: center; min-width: 0; height: 100%; overflow: hidden; padding: 16px; background: var(--elevated); }
  /* A flat ground with a little of the paint in it, never a gradient or a glow. */
  .tinted { background: color-mix(in srgb, var(--c) 13%, var(--surface)); }
  :global(html[data-theme='light']) .tinted { background: color-mix(in srgb, var(--c) 11%, var(--surface)); }
  /* One px of the full-size drawing, smaller where the place is. */
  .in { --u: min(1px, 100cqh / var(--tall), 100cqi / var(--wide)); display: grid; justify-items: center; gap: calc(10 * var(--u)); min-width: 0; transition: transform var(--dur-move, .28s) var(--ease); }
  .large .in { gap: calc(20 * var(--u)); }
  .badges { display: flex; align-items: center; justify-content: center; gap: calc(10 * var(--u)); max-width: 100%; }
  .badges :global(.badge) { width: calc(var(--px) * var(--u)); height: calc(var(--px) * var(--u)); }
  .large .badges { gap: calc(20 * var(--u)); }
  .nm { display: flex; justify-content: center; max-width: 100%; min-width: 0; font-size: min(calc(var(--s) * var(--u)), calc(100cqi / var(--n) * 1.5)); font-weight: 700; line-height: 1.25; letter-spacing: -.02em; }
  .more { font-size: min(var(--t-fine), calc(16 * var(--u))); line-height: 1.25; color: var(--muted); }
  .dim .in { opacity: .55; }
</style>
