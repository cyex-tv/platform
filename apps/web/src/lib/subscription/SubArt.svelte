<script lang="ts">
  // One piece of the site's 3D artwork (art.ts) in a box its parent sizes. Decoration only: hidden
  // from screen readers and never in the way of a click. A picture of the piece in its resting pose
  // (static/home/art-<kind>-{dark,light}.webp) shows first and is all phones and devices without 3D
  // get (lib/home/capable); elsewhere the live piece takes over from the same pose once it is about
  // to scroll into view. Reduced motion keeps the live piece standing still.
  // `level` and `burst` reach the live piece: how brightly its neon burns, and a success (a new
  // value each time; the picture answers with a short flash instead).
  import { loadPieces } from '$lib/art/load';
  import { onStyle, still } from '$lib/art/style.svelte';
  import { capable, motionReduced, readEnv } from '$lib/home/capable';
  import { settled } from '$lib/home/settle';
  import type { Art, ArtKind } from './art';

  type Props = { kind: ArtKind; level?: number; burst?: unknown };
  let { kind, level = 1, burst = null }: Props = $props();

  // The front page's pictures are 3 by 2, the rest square.
  const width = $derived(['extension', 'deck', 'api', 'cosmetics', 'personal', 'modifiers'].includes(kind) ? 600 : 400);

  let canvas: HTMLCanvasElement;
  let live = $state(false);
  let art = $state.raw<Art | null>(null);
  let flash = $state(0);

  $effect(() => {
    art?.level(level);
  });
  let lastBurst: unknown = null;
  $effect(() => {
    const b = burst;
    if (!b || b === lastBurst) return;
    lastBurst = b;
    art?.burst();
    flash++;
  });

  onStyle(() => {
    let gone = false;
    let failed = false;
    let starting = false;
    let near = false;
    const motion = matchMedia('(prefers-reduced-motion: reduce)');
    const wide = matchMedia('(min-width: 720px)');

    const stop = () => {
      live = false;
      art?.dispose();
      art = null;
    };

    async function start() {
      if (art || failed || gone || starting || !near) return;
      starting = true;
      try {
        await settled();
        if (gone || art || !wide.matches || !capable({ ...readEnv(), reducedMotion: false })) return;
        // Marks for the page's own timeline: when the 3D was asked for (after first paint and load).
        performance.mark('sub-art:load');
        const { mountArt } = await loadPieces();
        if (gone || !wide.matches) return;
        art = mountArt(canvas, kind, {
          still: motionReduced(),
          onReady: () => {
            if (!performance.getEntriesByName('sub-art:ready').length) performance.mark('sub-art:ready');
            live = true;
          },
          onFail: () => {
            failed = true;
            stop();
          },
        });
      } catch {
        failed = true;
        stop();
      } finally {
        starting = false;
      }
    }

    // The motion setting changed (the system's or the site's own): remount with the new pose policy.
    const onMotion = () => {
      stop();
      void start();
    };
    motion.addEventListener('change', onMotion);
    const onWide = () => (wide.matches ? void start() : stop());
    wide.addEventListener('change', onWide);
    const site = new MutationObserver(onMotion);
    site.observe(document.documentElement, { attributes: true, attributeFilter: ['data-motion'] });
    // Each piece starts as it comes near, so a page with many builds them one by one as you scroll.
    const come = () => {
      io?.disconnect();
      near = true;
      void start();
    };
    const io = 'IntersectionObserver' in window ? new IntersectionObserver((seen) => seen.some((e) => e.isIntersecting) && come(), { rootMargin: '300px' }) : null;
    if (io) io.observe(canvas);
    else come();
    return () => {
      gone = true;
      io?.disconnect();
      motion.removeEventListener('change', onMotion);
      wide.removeEventListener('change', onWide);
      site.disconnect();
      stop();
    };
  });
</script>

<div class="art" class:live aria-hidden="true">
  {#key flash}
    <span class="fb" class:lit={flash > 0}>
      <!-- Lazy: only the one for the theme in use loads (the other is display: none). -->
      <img class="dark" src={still(`art-${kind}-dark.webp`)} {width} height="400" alt="" loading="lazy" decoding="async" />
      <img class="light" src={still(`art-${kind}-light.webp`)} {width} height="400" alt="" loading="lazy" decoding="async" />
    </span>
  {/key}
  <canvas bind:this={canvas}></canvas>
</div>

<style>
  .art { position: relative; width: 100%; height: 100%; pointer-events: none; contain: strict; }
  .fb { position: absolute; inset: 0; transition: opacity .4s var(--ease); }
  img { display: block; width: 100%; height: 100%; object-fit: contain; }
  .light { display: none; }
  :global([data-theme='light']) .light { display: block; }
  :global([data-theme='light']) .dark { display: none; }
  /* A success: the picture flashes and settles. */
  .fb.lit { animation: lit .8s var(--ease) both; }
  @keyframes lit { from { filter: brightness(1.7); } }
  :global(html[data-motion='reduce']) .fb.lit { animation: none; }
  @media (prefers-reduced-motion: reduce) { .fb.lit { animation: none; } }
  canvas { position: absolute; inset: 0; display: block; width: 100%; height: 100%; opacity: 0; transition: opacity .6s var(--ease); }
  .live canvas { opacity: 1; }
  .live .fb { opacity: 0; }
</style>
