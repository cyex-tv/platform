<script lang="ts">
  // An item at a glance, for rows (the gift dialog, what an item holds): its badge, or for a paint
  // "Aa" in the paint, in a small square on the page's ground. Decorative.
  import BadgeIcon from '$lib/cosmetics/BadgeIcon.svelte';
  import PaintedName from '$lib/cosmetics/PaintedName.svelte';
  import type { Badge, Paint } from '$lib/cosmetics/store.svelte';

  type Props = { badges?: Badge[]; paints?: Paint[]; size?: number };
  let { badges = [], paints = [], size = 40 }: Props = $props();
  const badge = $derived(badges[0] ?? null);
  const paint = $derived(paints[0] ?? null);
</script>

<span class="thumb" style:--s="{size}px" aria-hidden="true">
  {#if badge}<BadgeIcon {badge} size={Math.round(size * 0.7)} />{:else if paint}<span class="aa"><PaintedName name="Aa" {paint} /></span>{/if}
</span>

<style>
  .thumb { flex: none; display: grid; place-items: center; width: var(--s); height: var(--s); border: 1px solid var(--border); border-radius: var(--radius-btn);
    background: var(--bg); overflow: hidden; }
  .aa { font-size: calc(var(--s) * .42); font-weight: 700; letter-spacing: -.02em; }
</style>
