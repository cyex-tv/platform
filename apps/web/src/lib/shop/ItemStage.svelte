<script lang="ts">
  // An item as people will see it, on the buyer's own name and in the theme the page is in now.
  // First each cosmetic on its own, large: a badge by itself, a paint on your name by itself (as
  // the cosmetics preview draws them). Then the preview with your name: the badge in front of the
  // name in the paint, and (`hero`) the same as a chat line at real chat size. What the item lacks
  // comes from what you wear now: a badge is shown on your name in your own paint (or your role
  // colour without one), a paint with your own badge in front. A paint-only item skips the middle
  // line when you wear no badge (its large render is already your name in it). A card shows the
  // first badge and paint, smaller. Decorative: the caller names the item.
  import BadgeIcon from '$lib/cosmetics/BadgeIcon.svelte';
  import PaintedName from '$lib/cosmetics/PaintedName.svelte';
  import { looks, wantLooks, type Badge, type Paint } from '$lib/cosmetics/store.svelte';
  import { session } from '$lib/tool/session.svelte';

  type Props = { badges: Badge[]; paints: Paint[]; name: string; size?: 'card' | 'hero'; dim?: boolean };
  let { badges, paints, name, size = 'card', dim = false }: Props = $props();

  const hero = $derived(size === 'hero');
  // A bundle shows every piece in the item view (four of each at most), the first of each on a card.
  const shownBadges = $derived(badges.slice(0, hero ? 4 : 1));
  const shownPaints = $derived(paints.slice(0, hero ? 4 : 1));
  // Signed in, your look (badge, paint and role colour) fills in what the item doesn't have.
  const me = $derived(session.me?.id ?? null);
  $effect(() => {
    if (me) wantLooks([me]);
  });
  const mine = $derived(me ? looks[me] : undefined);
  const badge = $derived(badges[0] ?? mine?.badge ?? null);
  const paint = $derived(paints[0] ?? mine?.paint ?? null);
  const color = $derived(mine?.nameColor ?? null);
  const badgePx = $derived(hero ? (shownBadges.length > 2 ? 64 : 88) : 52);
  const paintPx = $derived(hero ? 34 : 24);
</script>

<div class="stage {size}" class:dim aria-hidden="true">
  <div class="large">
    {#if shownBadges.length}
      <span class="badges">{#each shownBadges as b (b.id)}<BadgeIcon badge={b} size={badgePx} />{/each}</span>
    {/if}
    {#each shownPaints as p (p.id)}
      <span class="paint" style:font-size="{paintPx}px"><PaintedName {name} paint={p} size={paintPx} /></span>
    {/each}
  </div>
  {#if badge}
    <span class="name"><PaintedName {name} {paint} {badge} {color} badgeSize={hero ? 20 : 18} /></span>
  {/if}
  {#if hero}<span class="chat"><PaintedName {name} {paint} {badge} {color} /><span class="msg">: hi chat</span></span>{/if}
</div>

<style>
  /* A raised flat step (height as a colour, no light behind it): the item stands on it, and stands out by its size. */
  .stage { position: relative; display: grid; justify-items: center; align-content: center; gap: 14px; min-width: 0; overflow: hidden; padding: 20px 16px;
    background: var(--elevated); }
  .card { height: 184px; gap: 12px; }
  .hero { min-height: 280px; gap: 16px; padding: 28px 20px 22px; }
  /* The large renders: badges in a row, each paint on its own line, centred together. */
  .large { transition: transform var(--dur-move) var(--ease); display: flex; flex-wrap: wrap; align-items: center; justify-content: center; gap: 12px 24px; max-width: 100%; min-width: 0; }
  .badges { display: flex; flex-wrap: wrap; align-items: center; justify-content: center; gap: 16px; }
  .paint { display: flex; justify-content: center; max-width: 100%; min-width: 0; font-weight: 700; letter-spacing: -.015em; line-height: 1.15; }
  .hero .badges + .paint, .hero .paint + .paint { flex-basis: 100%; }
  .name { display: flex; justify-content: center; max-width: 100%; min-width: 0; font-weight: 700; letter-spacing: -.01em; }
  .card .name { font-size: 15px; }
  .hero .name { font-size: 20px; }
  .chat { display: flex; align-items: center; max-width: 100%; min-width: 0; padding: 6px 12px; border: 1px solid var(--border); border-radius: var(--radius-btn);
    background: var(--surface); font-size: 13px; font-weight: 700; }
  .msg { flex: none; font-weight: 400; color: var(--muted); }
  .dim > * { opacity: .55; }
</style>
