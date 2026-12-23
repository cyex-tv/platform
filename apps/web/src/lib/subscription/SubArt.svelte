<script lang="ts">
  // One piece of the subscription's 3D artwork (art.ts) in a box its parent sizes. Decoration only:
  // hidden from screen readers and never in the way of a click. Until its first frame is drawn, and
  // on devices that don't get 3D (lib/home/capable), the box shows the benefit's icon instead, so
  // the page reads the same without it. Phones under 720px keep the icon. On capable devices
  // reduced motion shows the same chrome object in its still pose.
  // `still` names a pre-rendered picture of the piece (static/home/art-<still>-{dark,light}.webp),
  // shown instead of the icon wherever the live piece isn't, phones included.
  // `level` and `burst` reach the live piece: how brightly its neon burns, and a success (a new value
  // each time; the fallback plate answers with a short ring instead).
  import { onMount } from 'svelte';
  import Icon, { type IconName } from '$lib/components/Icon.svelte';
  import { capable, motionReduced, readEnv } from '$lib/home/capable';
  import { settled } from '$lib/home/settle';
  import type { Art, ArtKind } from './art';

  type Props = { kind: ArtKind; icon: IconName; iconSize?: number; level?: number; burst?: unknown; still?: string };
  let { kind, icon, iconSize = 28, level = 1, burst = null, still }: Props = $props();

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
        if (gone || art || !wide.matches || !capable({ ...readEnv(), reducedMotion: false })) return;
        // Marks for the page's own timeline: when the 3D was asked for (after first paint and load).
        performance.mark('sub-art:load');
        const { mountArt } = await import('./art');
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
    {#if still}
      <!-- Lazy: only the one for the theme in use loads (the other is display: none). -->
      <img class="pic dark" src="/home/art-{still}-dark.webp" width="400" height="400" alt="" loading="lazy" decoding="async" />
      <img class="pic light" src="/home/art-{still}-light.webp" width="400" height="400" alt="" loading="lazy" decoding="async" />
    {:else}{#key flash}<span class="plate" class:lit={flash > 0} style:--s="{Math.round(iconSize * 2.4)}px"><Icon name={icon} size={iconSize} /></span>{/key}{/if}
  </span>
  <canvas bind:this={canvas}></canvas>
</div>

<style>
  .art { position: relative; width: 100%; height: 100%; pointer-events: none; contain: strict; }
  .fb { position: absolute; inset: 0; display: grid; place-items: center; transition: opacity .4s var(--ease); }
  .pic { grid-area: 1 / 1; width: 100%; height: 100%; object-fit: contain; }
  .pic.light { display: none; }
  :global([data-theme='light']) .pic.light { display: block; }
  :global([data-theme='light']) .pic.dark { display: none; }
  /* The fallback: a raised plate with the icon in the accent's text colour; flat, no glow round it. */
  .plate { display: grid; place-items: center; width: min(var(--s), 72%); aspect-ratio: 1; border: 1px solid var(--border-strong); border-radius: 22%;
    background: var(--elevated); color: var(--accent-text); box-shadow: inset 0 1px 0 var(--border-strong); }
  /* A tap answers with a ring in the accent that settles back (a hairline, not a blur). */
  .plate.lit { animation: lit .6s var(--ease) both; }
  @keyframes lit { from { box-shadow: 0 0 0 6px var(--accent-dim), inset 0 1px 0 var(--border-strong); } }
  :global(html[data-motion='reduce']) .plate.lit { animation: none; }
  @media (prefers-reduced-motion: reduce) { .plate.lit { animation: none; } }
  canvas { position: absolute; inset: 0; display: block; width: 100%; height: 100%; opacity: 0; transition: opacity .6s var(--ease); }
  .live canvas { opacity: 1; }
  .live .fb { opacity: 0; }
</style>
