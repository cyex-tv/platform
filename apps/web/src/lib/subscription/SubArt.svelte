<script lang="ts">
  // One piece of the subscription's 3D artwork (art.ts) in a box its parent sizes. Decoration only:
  // hidden from screen readers and never in the way of a click. Until its first frame is drawn, and
  // on devices that don't get 3D (lib/home/capable), the box shows the benefit's icon instead, so
  // the page reads the same without it. Under reduced motion the piece stands still.
  import { onMount } from 'svelte';
  import Icon, { type IconName } from '$lib/components/Icon.svelte';
  import { capable, motionReduced, readEnv } from '$lib/home/capable';
  import { settled } from '$lib/home/settle';
  import type { Art, ArtKind } from './art';

  let { kind, icon, iconSize = 28 }: { kind: ArtKind; icon: IconName; iconSize?: number } = $props();

  let canvas: HTMLCanvasElement;
  let live = $state(false);

  onMount(() => {
    let art: Art | null = null;
    let gone = false;
    let failed = false;
    let starting = false;
    const motion = matchMedia('(prefers-reduced-motion: reduce)');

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
        // Reduced motion doesn't rule it out (it stands still instead); the rest of capable() does.
        if (gone || art || !capable({ ...readEnv(), reducedMotion: false })) return;
        const { mountArt } = await import('./art');
        if (gone) return;
        art = mountArt(canvas, kind, {
          still: motionReduced(),
          onReady: () => (live = true),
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
      motion.removeEventListener('change', onMotion);
      site.disconnect();
      stop();
    };
  });
</script>

<div class="art" class:live aria-hidden="true">
  <span class="fb"><Icon name={icon} size={iconSize} /></span>
  <canvas bind:this={canvas}></canvas>
</div>

<style>
  .art { position: relative; width: 100%; height: 100%; pointer-events: none; contain: strict; }
  .fb { position: absolute; inset: 0; display: grid; place-items: center; color: var(--dim); transition: opacity .4s var(--ease); }
  canvas { position: absolute; inset: 0; display: block; width: 100%; height: 100%; opacity: 0; transition: opacity .6s var(--ease); }
  .live canvas { opacity: 1; }
  .live .fb { opacity: 0; }
</style>
