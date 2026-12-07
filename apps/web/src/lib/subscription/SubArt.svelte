<script lang="ts">
  // One piece of the subscription's 3D artwork (art.ts) in a box its parent sizes. Decoration only:
  // hidden from screen readers and never in the way of a click. Until its first frame is drawn, and
  // on devices that don't get 3D (lib/home/capable), the box shows the benefit's icon instead, so
  // the page reads the same without it. Reduced motion (the system's or the site's own, at any time)
  // and phones (under 720px) keep the fallback too: a plate with the icon, drawn in CSS, lighter
  // under reduced motion, so neither loads three.js.
  // `level` and `burst` reach the live piece: how brightly its neon burns, and a success (a new value
  // each time; the fallback plate answers with a short glow instead).
  import { onMount } from 'svelte';
  import Icon, { type IconName } from '$lib/components/Icon.svelte';
  import { capable, motionReduced, readEnv } from '$lib/home/capable';
  import { settled } from '$lib/home/settle';
  import type { Art, ArtKind } from './art';

  type Props = { kind: ArtKind; icon: IconName; iconSize?: number; level?: number; burst?: unknown };
  let { kind, icon, iconSize = 28, level = 1, burst = null }: Props = $props();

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

  onMount(() => {
    let gone = false;
    let failed = false;
    let starting = false;
    const motion = matchMedia('(prefers-reduced-motion: reduce)');
    const wide = matchMedia('(min-width: 720px)');

    const stop = () => {
      live = false;
      art?.dispose();
      art = null;
    };

    async function start() {
      if (art || failed || gone || starting) return;
      starting = true;
      try {
        await settled();
        if (gone || art || !wide.matches || !capable(readEnv())) return;
        // Marks for the page's own timeline: when the 3D was asked for (after first paint and load).
        performance.mark('sub-art:load');
        const { mountArt } = await import('./art');
        if (gone || motionReduced()) return;
        art = mountArt(canvas, kind, {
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

    // The motion setting changed (the system's or the site's own): the plate, or the 3D again.
    const onMotion = () => {
      stop();
      void start();
    };
    motion.addEventListener('change', onMotion);
    const onWide = () => (wide.matches ? void start() : stop());
    wide.addEventListener('change', onWide);
    const site = new MutationObserver(onMotion);
    site.observe(document.documentElement, { attributes: true, attributeFilter: ['data-motion'] });
    void start();
    return () => {
      gone = true;
      motion.removeEventListener('change', onMotion);
      wide.removeEventListener('change', onWide);
      site.disconnect();
      stop();
    };
  });
</script>

<div class="art" class:live aria-hidden="true">
  <span class="fb">
    {#key flash}<span class="plate" class:lit={flash > 0} style:--s="{Math.round(iconSize * 2.4)}px"><Icon name={icon} size={iconSize} /></span>{/key}
  </span>
  <canvas bind:this={canvas}></canvas>
</div>

<style>
  .art { position: relative; width: 100%; height: 100%; pointer-events: none; contain: strict; }
  .fb { position: absolute; inset: 0; display: grid; place-items: center; transition: opacity .4s var(--ease); }
  /* The fallback: a raised plate with the icon lit in the accent's text colour, on a soft glow. */
  .plate { display: grid; place-items: center; width: min(var(--s), 72%); aspect-ratio: 1; border: 1px solid var(--border-strong); border-radius: 22%;
    background: linear-gradient(160deg, var(--elevated-2), var(--surface) 70%); color: var(--accent-text);
    box-shadow: 0 0 0 6px var(--accent-wash), 0 18px 40px -18px var(--accent-glow), inset 0 1px 0 var(--border-strong); }
  .plate.lit { animation: lit 1.2s var(--ease) both; }
  @keyframes lit { from { box-shadow: 0 0 0 14px var(--accent-dim), 0 0 60px 0 var(--accent-glow), inset 0 1px 0 var(--border-strong); } }
  /* Reduced motion: the plate alone, flatter and without the glow round it. */
  :global(html[data-motion='reduce']) .plate { box-shadow: inset 0 1px 0 var(--border-strong); background: var(--surface); }
  :global(html[data-motion='reduce']) .plate.lit { animation: none; box-shadow: 0 0 0 10px var(--accent-dim), 0 0 48px 0 var(--accent-glow); }
  @media (prefers-reduced-motion: reduce) { .plate { box-shadow: inset 0 1px 0 var(--border-strong); background: var(--surface); } }
  @media (prefers-reduced-motion: reduce) { .plate.lit { animation: none; box-shadow: 0 0 0 10px var(--accent-dim), 0 0 48px 0 var(--accent-glow); } }
  canvas { position: absolute; inset: 0; display: block; width: 100%; height: 100%; opacity: 0; transition: opacity .6s var(--ease); }
  .live canvas { opacity: 1; }
  .live .fb { opacity: 0; }
</style>
