<script lang="ts">
  import { onMount } from 'svelte';
  import { capable, readEnv } from '$lib/home/capable';
  import { settled } from '$lib/home/settle';
  import { REDUCED_MOTION, stillNow } from '$lib/media.svelte';
  import type { bannerScene } from './banner-scene';

  let field: HTMLDivElement;
  let canvas: HTMLCanvasElement;
  let live = $state(false);

  onMount(() => {
    if (typeof ResizeObserver === 'undefined' || typeof IntersectionObserver === 'undefined') return;
    const band = field.parentElement!;
    const motion = matchMedia(REDUCED_MOTION);
    let scene: ReturnType<typeof bannerScene> | undefined;
    let visible = false, pending = false, gone = false, failed = false;
    let width = 0, height = 0;

    function stop() {
      scene?.dispose();
      scene = undefined;
      live = false;
    }
    function fallback() {
      failed = true;
      stop();
    }
    const inView = () => visible && !document.hidden && width > 0;
    async function sync() {
      if (gone || failed) return;
      if (scene) {
        scene.run(inView() && !stillNow());
      }
      if (scene || pending || !inView()) return;
      pending = true;
      try {
        await settled();
        if (gone || !inView() || !capable({ ...readEnv(), reducedMotion: false })) return;
        const { bannerScene } = await import('./banner-scene');
        if (gone || !inView()) return;
        scene = bannerScene(canvas);
        scene.resize(width, height);
        // resize draws the whole scene once, including the orbiting pieces.
        scene.run(!stillNow());
        live = true;
      } catch {
        fallback();
      } finally {
        pending = false;
      }
    }

    function fit() {
      const box = band.getBoundingClientRect();
      const actions = band.querySelector('.acts')?.getBoundingClientRect();
      const stacked = actions && actions.width > 0 && actions.left <= box.left + 1;
      const right = !stacked && actions?.width ? actions.left : box.right;
      let left = box.left;
      for (const el of band.querySelectorAll('.ring, .name, .flags, .facts > li')) {
        left = Math.max(left, el.getBoundingClientRect().right);
      }
      const available = right - left - 16;
      const h = Math.min(120, stacked ? actions.top - box.top : box.height, available * 0.72);
      const w = available < 60 || h < 36 ? 0 : Math.min(800, available);
      field.style.left = (left + right - w) / 2 - box.left + 'px';
      field.style.width = w + 'px';
      field.style.height = Math.max(0, h) + 'px';
      if (w === width && h === height) return;
      width = w;
      height = h;
      if (width) scene?.resize(width, height);
      void sync();
    }
    const resize = new ResizeObserver(fit);
    function observe() {
      resize.disconnect();
      resize.observe(band);
      for (const el of band.querySelectorAll('.acts, .name, .flags, .facts > li')) resize.observe(el);
      fit();
    }
    const content = new MutationObserver(observe);
    content.observe(band, { childList: true, subtree: true });
    observe();
    const view = new IntersectionObserver(([entry]) => {
      visible = entry.isIntersecting;
      void sync();
    });
    view.observe(band);
    canvas.addEventListener('webglcontextlost', fallback);
    motion.addEventListener('change', sync);
    document.addEventListener('visibilitychange', sync);
    return () => {
      gone = true;
      resize.disconnect();
      content.disconnect();
      view.disconnect();
      canvas.removeEventListener('webglcontextlost', fallback);
      motion.removeEventListener('change', sync);
      document.removeEventListener('visibilitychange', sync);
      stop();
    };
  });
</script>

<div class="field" class:live bind:this={field} aria-hidden="true">
  <canvas bind:this={canvas}></canvas>
</div>

<style>
  .field { position: absolute; overflow: clip; top: 0; width: 0; height: 0; pointer-events: none;
    background: radial-gradient(ellipse 50% 50% at center, color-mix(in srgb, var(--accent) 12%, transparent), transparent); }
  .field::before { content: ''; position: absolute; left: 50%; height: 100%; aspect-ratio: 1; transform: translateX(-50%) rotate(-12deg);
    background: url('/home/logo-3d-dark-420.avif') center / auto 84% no-repeat; }
  :global([data-theme='light']) .field::before { background-image: url('/home/logo-3d-light-420.avif'); }
  .field.live::before { display: none; }
  canvas { display: block; width: 100%; height: 100%; opacity: 0;
    mask-image: linear-gradient(transparent, black 8%, black 91%, transparent); }
  .live canvas { opacity: 1; }
</style>
