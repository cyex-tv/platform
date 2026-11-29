<script lang="ts">
  // The hero's 3D backdrop (hero-field.ts): pieces of the logo scattered around the copy and the
  // logo, across the whole width of the window. Decoration only: hidden from screen readers, never
  // in the way of a click. Like the 3D logo it loads after the page has settled, on capable devices
  // only (nothing shows elsewhere: the page reads the same without it), and fades in once its first
  // frame is drawn. Under reduced motion (the system's or the site's own, turned on at any time) it
  // stands still. Phones (under 720px wide, where the page hides it) don't load it at all.
  import { onMount } from 'svelte';
  import { capable, motionReduced, readEnv } from './capable';
  import { settled } from './settle';
  import type { Box, Field } from './hero-field';

  /** What the pieces stay off: the elements on top of the field (the copy, the logo), each with how
   * much of its box to leave out at the sides (the logo's square box is wider than the logo). */
  type Avoid = { el: HTMLElement | undefined; shrink?: number };
  let { avoid = [] }: { avoid?: Avoid[] } = $props();

  let host: HTMLDivElement;
  // Their boxes, padded a little, relative to the field.
  const boxes = (): Box[] => {
    const o = host.getBoundingClientRect();
    return avoid.flatMap(({ el, shrink = 0 }) => {
      if (!el) return [];
      const r = el.getBoundingClientRect();
      const dx = r.width * shrink - 16;
      const dy = r.height * shrink - 16;
      return [{ left: r.left - o.left + dx, top: r.top - o.top + dy, right: r.right - o.left - dx, bottom: r.bottom - o.top - dy }];
    });
  };
  let live = $state(false);

  onMount(() => {
    let field: Field | null = null;
    let canvas: HTMLCanvasElement | null = null;
    let gone = false;
    let failed = false;
    let starting = false;
    const motion = matchMedia('(prefers-reduced-motion: reduce)');
    const wide = matchMedia('(min-width: 720px)');

    const stop = () => {
      live = false;
      field?.dispose();
      field = null;
      canvas?.remove();
      canvas = null;
    };

    async function start() {
      if (field || failed || gone || starting) return;
      starting = true;
      try {
        await settled();
        // Reduced motion doesn't rule it out here (it stands still instead); the rest of capable() does.
        if (gone || field || !wide.matches || !capable({ ...readEnv(), reducedMotion: false })) return;
        const { mountField } = await import('./hero-field');
        if (gone) return;
        canvas = document.createElement('canvas');
        host.append(canvas);
        field = mountField(canvas, host, {
          still: motionReduced(),
          avoid: boxes,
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

    // The motion setting changed: start again, moving or still.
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

<div class="hero-field" class:live bind:this={host} aria-hidden="true"></div>

<style>
  .hero-field { position: absolute; inset: 0; pointer-events: none; contain: strict; }
  .hero-field :global(canvas) { display: block; width: 100%; height: 100%; opacity: 0; transition: opacity .8s var(--ease); }
  /* Part strength: it belongs to the background, under the logo and the copy. */
  .live :global(canvas) { opacity: .85; }
</style>
