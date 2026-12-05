<script lang="ts">
  // An account's picture with a letter fallback (no image, or one that fails to load; a new `src`
  // tries again). A rounded square with the small radius token at every size (owner, 2026/12/03:
  // squarer pictures, like cyex deck), the one place an account picture is drawn. Its size is
  // fixed up front, so nothing shifts. Decorative: the name next to it is the text.
  // `tone="tool"` sits on the signed-in pages' ground (cyex-app chip grey). Pictures load lazily
  // and decode off the main thread; `eager` is for the ones in view at first paint (the header's,
  // the profile's own). `fill` takes the box it is in (the header's account button, which is all
  // picture); `size` then only sets the letter and the picture's own dimensions.
  //
  // A cyex.tv picture that moves (ADR 0051: an account's URL ending `#animated`, or `animated` for
  // a picture's own files) shows its still first frame (`4x_static.webp`) under reduced motion. A
  // still picture has no such file and isn't asked for it; a miss still falls back to `src`.
  //   <Avatar src={me.avatar} name={me.displayName} size={28} />
  import { clean } from '$lib/format';
  import { media, REDUCED_MOTION } from '$lib/media.svelte';
  import { stillOf } from './avatar';

  type Props = { src?: string | null; name: string; size?: number; tone?: 'web' | 'tool'; eager?: boolean; animated?: boolean; fill?: boolean };
  let { src = null, name, size = 72, tone = 'web', eager = false, animated = false, fill = false }: Props = $props();

  const calm = $derived(media(REDUCED_MOTION).matches);
  const still = $derived(calm ? stillOf(src, animated) : null);
  // The URLs that failed to load: a still that isn't there falls back to `src`, a `src` that
  // fails shows the letter; a different `src` gets a fresh try.
  let failed = $state<string[]>([]);
  $effect(() => {
    void src;
    failed = [];
  });
  const shown = $derived(still && !failed.includes(still) ? still : src && !failed.includes(src) ? src : null);
  const initial = $derived([...clean(name).trim()][0]?.toUpperCase() ?? '?');
</script>

<span
  class="av tone-{tone}"
  style:width={fill ? '100%' : `${size}px`}
  style:height={fill ? '100%' : `${size}px`}
  style:font-size="{Math.round(size * (tone === 'tool' ? 0.45 : 0.42))}px"
  aria-hidden="true"
>
  {#if shown}
    <img src={shown} alt="" width={size} height={size} loading={eager ? 'eager' : 'lazy'} decoding="async" onerror={() => (failed = [...failed, shown])} />
  {:else}
    {initial}
  {/if}
</span>

<style>
  .av { flex: none; display: inline-grid; place-items: center; overflow: hidden; border-radius: var(--radius); line-height: 1;
    background: var(--surface-2); border: 1px solid var(--border); color: var(--muted); font-weight: 600;
    -webkit-user-select: none; user-select: none; }
  .tone-tool { background: var(--neutral-chip, var(--surface-2)); border: 0; font-weight: 600; }
  img { display: block; width: 100%; height: 100%; object-fit: cover; }
</style>
