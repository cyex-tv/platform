<script lang="ts">
  // An item as people will see it, on the buyer's own name and in the theme the page is in now:
  // the badge large on top (when the item has one), then the name in the paint with the badge in
  // front, then (`hero`) the same name in a chat line at real chat size. A card shows it smaller.
  // Decorative: the caller names the item; the picture is hidden from screen readers.
  import BadgeIcon from '$lib/cosmetics/BadgeIcon.svelte';
  import PaintedName from '$lib/cosmetics/PaintedName.svelte';
  import type { Badge, Paint } from '$lib/cosmetics/store.svelte';

  type Props = { badges: Badge[]; paints: Paint[]; name: string; size?: 'card' | 'hero'; dim?: boolean };
  let { badges, paints, name, size = 'card', dim = false }: Props = $props();

  const badge = $derived(badges[0] ?? null);
  const paint = $derived(paints[0] ?? null);
  const hero = $derived(size === 'hero');
</script>

<div class="stage {size}" class:dim class:bare={!badge} aria-hidden="true">
  {#if badge}<span class="big"><BadgeIcon {badge} size={hero ? 96 : 56} /></span>{/if}
  <span class="name"><PaintedName {name} {paint} {badge} badgeSize={hero ? 24 : 20} /></span>
  {#if hero}<span class="chat"><PaintedName {name} {paint} {badge} /><span class="msg">: hi chat</span></span>{/if}
</div>

<style>
  /* The page's own ground with a pool of the accent's light behind the item. */
  .stage { position: relative; display: grid; justify-items: center; align-content: center; gap: 12px; min-width: 0; overflow: hidden; padding: 20px 16px;
    background: radial-gradient(60% 70% at 50% 40%, var(--accent-wash), transparent 75%), var(--bg); }
  .card { height: 184px; }
  .hero { min-height: 260px; gap: 14px; padding: 28px 20px 22px; }
  .big { display: grid; place-items: center; }
  .card .big { height: 56px; }
  .hero .big { height: 96px; margin-bottom: 2px; }
  .name { display: flex; justify-content: center; max-width: 100%; min-width: 0; font-weight: 700; letter-spacing: -.01em; }
  .card .name { font-size: 20px; }
  .hero .name { font-size: 26px; }
  /* Paint only: the name is the whole picture, so it gets the room. */
  .card.bare .name { font-size: 26px; }
  .hero.bare .name { font-size: 34px; }
  .chat { display: flex; align-items: center; max-width: 100%; min-width: 0; padding: 6px 12px; border: 1px solid var(--border); border-radius: var(--radius-btn);
    background: var(--surface); font-size: 13px; font-weight: 700; }
  .msg { flex: none; font-weight: 400; color: var(--muted); }
  .dim > * { opacity: .55; }
</style>
