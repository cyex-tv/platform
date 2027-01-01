<script lang="ts">
  // A campaign's 3D piece in a box its parent sizes: the gift box (gift-art.ts), or for moving to
  // Stripe a card with two arrows going round it (subscription/pieces.ts). Decoration only: hidden from
  // screen readers and never in the way of a click. Until its first frame is drawn, and on devices
  // that don't get 3D (lib/home/capable: little memory or few cores, Save-Data, no WebGL), the box
  // is a line drawing of the same thing, so it reads the same without it. Under reduced motion the
  // 3D box is drawn once and stands still. Each start gets a fresh canvas: a WebGL context that was
  // given back can't be had again from the same element. One that fails is tried again a few times (art/retry).
  import { loadGift, loadPieces } from '$lib/art/load';
  import { retries } from '$lib/art/retry';
  import { onStyle } from '$lib/art/style.svelte';
  import { capable, motionReduced, readEnv } from '$lib/home/capable';
  import { settled } from '$lib/home/settle';
  import type { GiftArt } from './gift-art';

  let { compact = false, kind = 'gift' }: { compact?: boolean; kind?: 'gift' | 'move' } = $props();

  let host: HTMLDivElement;
  let live = $state(false);

  onStyle(() => {
    let art: GiftArt | null = null;
    let canvas: HTMLCanvasElement | null = null;
    let gone = false;
    let starting = false;
    const motion = matchMedia('(prefers-reduced-motion: reduce)');

    const retry = retries(() => void start());
    const fail = () => {
      stop();
      if (!gone) retry.failed();
    };
    const stop = () => {
      live = false;
      art?.dispose();
      art = null;
      canvas?.remove();
      canvas = null;
    };

    async function start() {
      if (art || gone || starting) return;
      starting = true;
      try {
        await settled();
        // Reduced motion doesn't rule it out (it stands still instead); the rest of capable() does.
        if (gone || art || !capable({ ...readEnv(), reducedMotion: false })) return;
        const mount = kind === 'gift' ? (await loadGift()).mountGift : await loadPieces().then(({ mountArt }) => (c: HTMLCanvasElement, o: Parameters<typeof mountArt>[2]) => mountArt(c, 'move', o));
        if (gone) return;
        canvas = document.createElement('canvas');
        host.append(canvas);
        let broke = false;
        const made = mount(canvas, {
          still: motionReduced(),
          onReady: () => {
            retry.runs();
            live = true;
          },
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

    // The motion setting changed (the system's or the site's own): start again, moving or still.
    const onMotion = () => {
      stop();
      void start();
    };
    motion.addEventListener('change', onMotion);
    const site = new MutationObserver(onMotion);
    site.observe(document.documentElement, { attributes: true, attributeFilter: ['data-motion'] });
    void start();
    return () => {
      gone = true;
      retry.stop();
      motion.removeEventListener('change', onMotion);
      site.disconnect();
      stop();
    };
  });
</script>

<div class="art" class:live class:compact aria-hidden="true" bind:this={host} data-testid="gift-art">
  {#if kind === 'move'}
    <svg class="fb" viewBox="0 0 120 120" fill="none" stroke-linecap="square" stroke-linejoin="miter">
      <g class="metal">
        <path d="M30 41h60v38H30zM35 46h50v28H35z" />
        <path d="M41 52h9v7h-9zM41 67h22" />
      </g>
      <g class="ribbon">
        <path d="M20 45a44 44 0 0 1 76-9M97 25v12H85" />
        <path d="M100 75a44 44 0 0 1-76 9M23 95V83h12" />
      </g>
    </svg>
  {:else}
    <svg class="fb" viewBox="0 0 120 120" fill="none" stroke-linecap="round" stroke-linejoin="round">
      <g class="metal">
        <!-- The lid, floating. -->
        <path d="M28 32 60 16 92 32 60 48Z" />
        <path d="M28 32v8l32 16 32-16v-8M60 48v8" />
        <!-- The open box. -->
        <path d="M30 62 60 47 90 62" />
        <path d="M30 62 60 77 90 62M30 62v30l30 15 30-15V62M60 77v30" />
      </g>
      <g class="ribbon">
        <path d="M44 24 76 40M76 24 44 40M44 40v8M76 40v8M45 69.5v30M75 69.5v30" />
        <path d="M60 31c-5-9-17-10-15-3 1 4 9 4 15 3ZM60 31c5-9 17-10 15-3-1 4-9 4-15 3Z" />
      </g>
      <g class="rays">
        <path d="M60 58v-4M48 60l-2-3M72 60l2-3" />
      </g>
    </svg>
  {/if}
</div>

<style>
  .art { position: relative; width: 100%; height: 100%; pointer-events: none; contain: strict; }
  .fb { position: absolute; inset: 0; margin: auto; width: min(100%, 220px); height: min(100%, 220px); transition: opacity .4s var(--ease); }
  .compact .fb { width: min(100%, 120px); height: min(100%, 120px); }
  .metal { stroke: var(--muted); stroke-width: 1.6; }
  .ribbon { stroke: var(--accent); stroke-width: 2.2; }
  .rays { stroke: var(--accent); stroke-width: 1.6; opacity: .7; }
  .art :global(canvas) { position: absolute; inset: 0; display: block; width: 100%; height: 100%; opacity: 0; transition: opacity .6s var(--ease); }
  .live :global(canvas) { opacity: 1; }
  .live .fb { opacity: 0; }
  @media (prefers-reduced-motion: reduce) { .fb, .art :global(canvas) { transition: none; } }
</style>
