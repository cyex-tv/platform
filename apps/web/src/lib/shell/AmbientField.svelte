<script lang="ts">
  import { onMount } from 'svelte';
  import { REDUCED_MOTION, stillNow } from '$lib/media.svelte';

  let canvas: HTMLCanvasElement;
  onMount(() => {
    if (typeof CanvasRenderingContext2D === 'undefined') return;
    const context = canvas.getContext('2d');
    if (!context) return;
    const ctx = context;
    const pref = matchMedia(REDUCED_MOTION);
    let width = 0, height = 0, time = 0, last = 0, id = 0, wait = 0;
    let colour = '';
    // Precompute soft points and tails instead of allocating gradients per frame.
    function sprite(tail: boolean) {
      const c = document.createElement('canvas');
      c.width = tail ? 128 : 24;
      c.height = tail ? 2 : 24;
      const g = c.getContext('2d')!;
      const fill = tail ? g.createLinearGradient(128, 0, 0, 0) : g.createRadialGradient(12, 12, 1, 12, 12, 12);
      fill.addColorStop(0, colour);
      fill.addColorStop(1, 'transparent');
      g.fillStyle = fill;
      g.fillRect(0, 0, c.width, c.height);
      return c;
    }
    let point: HTMLCanvasElement, trail: HTMLCanvasElement;
    const dots = Array.from({ length: 355 }, () => {
      const z = Math.random() ** 3;
      return {
        x: Math.random(), y: Math.random(), phase: Math.random(), life: 7 + Math.random() * 10,
        size: 2.5 + z * 10, alpha: (0.25 + Math.random() * 0.42) * (1 - z * 0.72),
      };
    });
    const rays = Array.from({ length: 24 }, () => ({
      x: Math.random() * 0.57 - 0.04, y: Math.random(), distance: 0.72 + Math.random() * 0.35,
      life: 10 + Math.random() * 6, alpha: 0.28 + Math.random() * 0.17,
    }));
    function paint() {
      ctx.clearRect(0, 0, width, height);
      const count = Math.min(dots.length, Math.max(68, Math.round(width * height / 4950)));
      for (let i = 0; i < count; i++) {
        const d = dots[i];
        const t = (time / d.life + d.phase) % 1;
        ctx.globalAlpha = d.alpha * Math.sin(Math.PI * t) ** 2;
        ctx.drawImage(point, d.x * width + 10 * Math.sin(t * 6 + i), d.y * (height + 40) - t * 40, d.size, d.size);
      }
      const lanes = Math.min(rays.length, Math.max(7, Math.round(width / 82)));
      for (let i = 0; i < lanes; i++) {
        const r = rays[i];
        const t = ((time / r.life + (i + 0.5) / lanes + 0.37) % 1) / 0.45;
        if (t >= 1) continue;
        const distance = Math.min(820, width * 0.55) * r.distance;
        const x = r.x * width + distance * t;
        const y = (0.13 + (i + r.y * 0.65) * 0.78 / lanes) * height;
        const length = Math.min(128, distance * 0.21);
        ctx.save();
        if (i % 2) {
          ctx.translate(width, 0);
          ctx.scale(-1, 1);
        }
        ctx.globalAlpha = r.alpha * Math.sin(Math.PI * t) ** 2;
        ctx.drawImage(trail, x, y, length, 1.4);
        ctx.drawImage(point, x + length - 5, y - 4, 10, 10);
        ctx.restore();
      }
    }
    // 30 pictures a second. Between two the timer waits, not the frame loop: on a fast screen (144 Hz
    // and up) asking for every frame kept the whole page drawing frames in which nothing moved.
    function loop(now: number) {
      if (now - last < 32) {
        id = requestAnimationFrame(loop);
        return;
      }
      if (last) time += Math.min(0.07, (now - last) / 1000);
      last = now;
      paint();
      wait = window.setTimeout(() => (id = requestAnimationFrame(loop)), 24);
    }
    function stop() {
      clearTimeout(wait);
      cancelAnimationFrame(id);
    }
    function sync() {
      stop();
      last = 0;
      if (document.hidden) return;
      const ratio = Math.min(devicePixelRatio, 1.5, 2200 / Math.max(1, innerWidth));
      width = innerWidth;
      height = innerHeight;
      canvas.width = Math.round(width * ratio);
      canvas.height = Math.round(height * ratio);
      ctx.setTransform(ratio, 0, 0, ratio, 0, 0);
      colour = getComputedStyle(document.documentElement).getPropertyValue('--accent').trim();
      point = sprite(false);
      trail = sprite(true);
      paint();
      if (!stillNow()) id = requestAnimationFrame(loop);
    }
    const theme = new MutationObserver(sync);
    theme.observe(document.documentElement, { attributes: true, attributeFilter: ['data-theme'] });
    window.addEventListener('resize', sync);
    document.addEventListener('visibilitychange', sync);
    pref.addEventListener('change', sync);
    sync();
    return () => {
      stop();
      theme.disconnect();
      window.removeEventListener('resize', sync);
      document.removeEventListener('visibilitychange', sync);
      pref.removeEventListener('change', sync);
    };
  });
</script>

<canvas class="ambient" bind:this={canvas} aria-hidden="true"></canvas>

<style>
  :global(body:has(.ambient)) { isolation: isolate; }
  :global(body:has(.ambient) .ip-tabs),
  :global(body:has(.ambient) .ip-main:not(:has(.tiles, .dashboard))) { background: var(--bg); }
  canvas { position: fixed; inset: 0; width: 100%; height: 100%; z-index: -1; pointer-events: none;
    mask-image: linear-gradient(transparent 4%, black 19%, black 88%, transparent); }
</style>
