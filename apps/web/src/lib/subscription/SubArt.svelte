<script lang="ts">
  // One piece of the site's 3D artwork (art.ts) in a box its parent sizes. Decoration only: hidden
  // from screen readers and never in the way of a click. A picture of the piece in its resting pose
  // (static/home/art-<kind>-{dark,light}.webp) shows first and is all phones and devices without 3D
  // get (lib/home/capable); elsewhere the live piece takes over from the same pose once it is about
  // to scroll into view. Reduced motion keeps the live piece standing still. Where the picture stays
  // it floats as the live piece does, and a live one that fails is tried again a few times (art/retry).
  // `level` and `burst` reach the live piece: how brightly its neon burns, and a success (a new
  // value each time; the picture answers with a short flash instead).
  import { loadPieces } from '$lib/art/load';
  import { retries } from '$lib/art/retry';
  import { onStyle, still } from '$lib/art/style.svelte';
  import { capable, motionReduced, readEnv } from '$lib/home/capable';
  import { settled } from '$lib/home/settle';
  import type { Art, ArtKind } from './art';

  type Props = { kind: ArtKind; level?: number; burst?: unknown };
  let { kind, level = 1, burst = null }: Props = $props();

  // The front page's pictures are 3 by 2, the rest square.
  const width = $derived(['extension', 'deck', 'api', 'cosmetics', 'personal', 'modifiers'].includes(kind) ? 600 : 400);

  // As the live pieces: about nine seconds up and down, and pieces side by side don't move in step.
  const pace = $derived(8 + ([...kind].reduce((n, c) => n + c.charCodeAt(0), 0) % 9) * 0.3);

  let box: HTMLDivElement;
  let canvas: HTMLCanvasElement;
  let live = $state(false);
  /** The live piece isn't coming, or not soon. */
  let resting = $state(false);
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
    let starting = false;
    let near = false;
    const motion = matchMedia('(prefers-reduced-motion: reduce)');
    const wide = matchMedia('(min-width: 720px)');

    const retry = retries(() => void start());

    const stop = () => {
      live = false;
      art?.dispose();
      art = null;
    };

    const fail = () => {
      stop();
      if (gone) return;
      resting = true;
      retry.failed();
    };
    /** The live piece takes over in its resting pose: a picture that was floating glides back to there, and the piece with it. */
    const ready = () => {
      if (!performance.getEntriesByName('sub-art:ready').length) performance.mark('sub-art:ready');
      retry.runs();
      const at = resting ? getComputedStyle(box).transform : 'none';
      live = true;
      resting = false;
      if (at && at !== 'none') box.animate([{ transform: at }, { transform: 'none' }], { duration: 1200, easing: 'ease-in-out' });
    };

    async function start() {
      if (art || gone || starting || !near) return;
      starting = true;
      try {
        // A file that never finishes loading keeps the page's load event, and this, waiting for good.
        await Promise.race([settled(), new Promise((done) => setTimeout(done, 8000))]);
        if (gone || art) return;
        const env = { ...readEnv(), reducedMotion: false };
        if (!wide.matches || !capable(env)) {
          resting = true;
          // Only the graphics context is missing: it may be back in a moment.
          if (wide.matches && capable({ ...env, webgl: true })) retry.failed();
          return;
        }
        // Marks for the page's own timeline: when the 3D was asked for (after first paint and load).
        performance.mark('sub-art:load');
        const { mountArt } = await loadPieces();
        if (gone) return;
        if (!wide.matches) {
          resting = true;
          return;
        }
        let broke = false;
        const made = mountArt(canvas, kind, {
          still: motionReduced(),
          onReady: ready,
          onFail: () => {
            broke = true;
            fail();
          },
        });
        if (broke) made.dispose();
        else art = made;
      } catch {
        fail();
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
    const onWide = () => {
      if (wide.matches) return void start();
      stop();
      resting = true;
    };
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
      retry.stop();
      io?.disconnect();
      motion.removeEventListener('change', onMotion);
      wide.removeEventListener('change', onWide);
      site.disconnect();
      stop();
    };
  });
</script>

<div class="art" class:live aria-hidden="true">
  <div class="box" class:floats={resting && !live} style:--every="{pace}s" bind:this={box}>
    {#key flash}
      <span class="fb" class:lit={flash > 0}>
        <!-- Lazy: only the one for the theme in use loads (the other is display: none). -->
        <img class="dark" src={still(`art-${kind}-dark.webp`)} {width} height="400" alt="" loading="lazy" decoding="async" />
        <img class="light" src={still(`art-${kind}-light.webp`)} {width} height="400" alt="" loading="lazy" decoding="async" />
      </span>
    {/key}
    <canvas bind:this={canvas}></canvas>
  </div>
</div>

<style>
  .art { position: relative; width: 100%; height: 100%; pointer-events: none; contain: strict; }
  .box { position: absolute; inset: 0; }
  /* The live piece's float (stage.ts): a sine, 1,65 % of the height each way, from its middle. */
  .floats { animation: float var(--every) infinite; }
  @keyframes float {
    0% { transform: none; animation-timing-function: cubic-bezier(.33, .52, .64, 1); }
    25% { transform: translateY(-1.65%); animation-timing-function: cubic-bezier(.37, 0, .63, 1); }
    75% { transform: translateY(1.65%); animation-timing-function: cubic-bezier(.36, 0, .67, .48); }
    100% { transform: none; }
  }
  :global(html[data-motion='reduce']) .floats { animation: none; }
  @media (prefers-reduced-motion: reduce) { :global(html:not([data-motion='full'])) .floats { animation: none; } }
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
