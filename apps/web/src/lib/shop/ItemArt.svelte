<script lang="ts">
  // An item drawn on the buyer's own name, for the shop's cards and its featured item, in the theme
  // the page is in. What the item is decides the picture: a paint is your name, large, in it; a badge
  // is the badge, large, with your name wearing it under it; a bundle is its badges in a row over your
  // name in each of its paints, and what doesn't fit is counted. The ground takes a little of the
  // paint's own colour (the API's, checked by paintColor), so items are told apart at a glance.
  // Subscription days in it (`days`, in words) are a line under the rest.
  // What the item lacks comes from what you wear now. Decorative: the caller names the item.
  import Icon from '$lib/components/Icon.svelte';
  import BadgeIcon from '$lib/cosmetics/BadgeIcon.svelte';
  import PaintedName from '$lib/cosmetics/PaintedName.svelte';
  import { paintColor } from '$lib/cosmetics/paint';
  import { looks, wantLooks, type Badge, type Paint } from '$lib/cosmetics/store.svelte';
  import { session } from '$lib/tool/session.svelte';

  type Props = { badges: Badge[]; paints: Paint[]; name: string; days?: string | null; large?: boolean; dim?: boolean };
  let { badges, paints, name, days = null, large = false, dim = false }: Props = $props();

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
  const tint = $derived(ps.length ? paintColor(ps[0]) : null);
</script>

<div class="art" class:large class:dim style:--c={tint} class:tinted={!!tint} style:--n={Math.max(6, [...name].length)} aria-hidden="true">
  <div class="in">
    {#if bs.length}
      <span class="badges">{#each bs as b (b.id)}<BadgeIcon badge={b} size={px} />{/each}</span>
    {/if}
    {#if ps.length}
      {#each ps as p (p.id)}
        <span class="nm" style:--s="{size}px"><PaintedName {name} paint={p} badge={null} /></span>
      {/each}
    {:else}
      <span class="nm" style:--s="{large ? 28 : 17}px"><PaintedName {name} paint={mine?.paint ?? null} badge={badges[0] ?? null} {color} badgeSize={large ? 28 : 18} /></span>
    {/if}
    {#if more > 0}<span class="more">and {more} more</span>{/if}
    {#if days}<span class="days"><Icon name="calendar" size={14} />+ {days}</span>{/if}
  </div>
</div>

<style>
  .art { container-type: inline-size; display: grid; align-content: center; min-width: 0; height: 100%; overflow: hidden; padding: 16px; background: var(--elevated); }
  /* A flat ground with a little of the paint in it, never a gradient or a glow. */
  .tinted { background: color-mix(in srgb, var(--c) 13%, var(--surface)); }
  :global(html[data-theme='light']) .tinted { background: color-mix(in srgb, var(--c) 11%, var(--surface)); }
  .in { display: grid; justify-items: center; gap: 10px; min-width: 0; transition: transform var(--dur-move, .28s) var(--ease); }
  .large .in { gap: 20px; }
  .badges { display: flex; flex-wrap: wrap; align-items: center; justify-content: center; gap: 12px; max-width: 100%; }
  .large .badges { gap: 20px; }
  .nm { display: flex; justify-content: center; max-width: 100%; min-width: 0; font-size: min(var(--s), calc(100cqi / var(--n) * 1.5)); font-weight: 700; line-height: 1.25; letter-spacing: -.02em; }
  .more { font-size: var(--t-fine); color: var(--muted); }
  .days { display: inline-flex; align-items: center; gap: 6px; max-width: 100%; padding: 4px 10px; border-radius: var(--radius-btn); background: var(--bg); color: var(--text); font-size: var(--t-fine); font-weight: 600; white-space: nowrap; }
  .days :global(svg) { color: var(--accent-text); }
  .dim .in { opacity: .55; }
</style>
