<script lang="ts">
  // A cosmetic badge at 18px (or `size`), sharp on dense screens: the file is picked from the
  // badge size ladder (18 to 512 px, see ./badgeFile), the smallest at or above size × the pixel
  // ratio, else the largest. Its tooltip is the badge's own; the picture is decorative next to a
  // name unless `label` asks otherwise. An animated badge draws its first frame at once and
  // moves once its animation has loaded (through the page's one queue) and while it is on screen;
  // under reduced motion it stays on the first frame (see ./anim.svelte).
  import type { Badge } from './store.svelte';
  import { reduced } from './reduced.svelte';
  import { badgeName } from '$lib/cosmetics/site-name.svelte';
  import { safeUrl } from './paint';
  import { badgeFiles, pickBadgeFile, pickSized } from './badgeFile';
  import { display } from '$lib/dpr.svelte';
  import { playback } from './anim.svelte';

  type Props = { badge: Pick<Badge, 'name' | 'tooltip' | 'image'> & { id?: string }; size?: number; label?: boolean };
  let { badge, size = 18, label = false }: Props = $props();

  const names = $derived(badge.image.files.map((f) => f.name));
  const animated = $derived(badge.image.animated);
  const url = (name: string) => safeUrl(`${badge.image.host.replace(/\/+$/, '')}/${name}`);
  // Before mount a srcset (width descriptors, with `sizes`) lets the browser pick; after it the
  // file is picked here, with no srcset (Chromium keeps removed images that have one in memory:
  // see pictureFor in $lib/emote).
  const picked = $derived(pickBadgeFile(names, size, display.dpr, animated));
  const still = $derived(badge.image.sized ? safeUrl(pickSized(badge.image.sized, size, display.dpr) ?? '') : picked ? url(picked.name) : null);
  // The animation of the same size when it has one, else the one the ladder picks for it.
  const moving = $derived.by(() => {
    if (badge.image.sized) return animated && !reduced.on && display.dpr !== 0 ? safeUrl(pickSized(badge.image.moving ?? [], size, display.dpr) ?? '') : null;
    if (!animated || reduced.on || display.dpr === 0 || !picked) return null;
    const same = picked.name.replace('_static', '');
    const name = names.includes(same) ? same : pickBadgeFile(names, size, display.dpr)?.name;
    return name && name !== picked.name ? url(name) : null;
  });
  let img = $state<HTMLImageElement>();
  const play = playback(() => img, () => moving);
  const one = $derived(still && (play.url ?? still));
  const set = $derived(
    display.dpr === 0 && !badge.image.sized
      ? badgeFiles(names, animated)
          .map((f) => (url(f.name) ? `${url(f.name)} ${f.px}w` : ''))
          .filter(Boolean)
          .join(', ') || undefined
      : undefined,
  );
</script>

{#if one}
  <img bind:this={img} class="badge" src={one} srcset={set} sizes={set ? `${size}px` : undefined} width={size} height={size} alt={label ? badgeName(badge) : ''} title={badge.tooltip || badge.name} loading="lazy" decoding="async" />
{:else}
  <span class="badge ph" style:width="{size}px" style:height="{size}px" title={badge.tooltip || badge.name} aria-hidden={!label}></span>
{/if}

<style>
  .badge { flex: none; display: inline-block; vertical-align: -0.2em; border-radius: var(--radius-sm); }
  .ph { background: var(--surface-2); }
</style>
