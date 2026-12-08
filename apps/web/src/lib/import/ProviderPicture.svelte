<script lang="ts">
  // An emote's picture on the platform it comes from (the preview's CDN URL; it isn't on our CDN
  // yet, so EmotePicture can't show it). In a fixed box, so nothing moves while it loads; lazy.
  // Under reduced motion an animated one shows its first frame, drawn once onto a canvas (drawing
  // a cross-site picture only taints the canvas, which is never read). A picture that doesn't load
  // leaves the name's first letter.
  import { reduced } from '$lib/cosmetics/reduced.svelte';

  let { src, name, animated = false, size = 56 }: { src: string; name: string; animated?: boolean; size?: number } = $props();
  let broken = $state(false);
  let canvas = $state<HTMLCanvasElement>();
  const still = $derived(animated && reduced.on);

  function loaded(ev: Event) {
    const img = ev.currentTarget as HTMLImageElement;
    if (!still || !canvas) return;
    const fit = size / Math.max(img.naturalWidth, img.naturalHeight, 1);
    const dpr = devicePixelRatio || 1;
    canvas.style.width = `${img.naturalWidth * fit}px`;
    canvas.style.height = `${img.naturalHeight * fit}px`;
    canvas.width = Math.max(1, Math.round(img.naturalWidth * fit * dpr));
    canvas.height = Math.max(1, Math.round(img.naturalHeight * fit * dpr));
    try {
      canvas.getContext('2d')?.drawImage(img, 0, 0, canvas.width, canvas.height);
    } catch {
      /* no canvas: the letter stays */
    }
  }
</script>

<span class="pp" style:--pp="{size}px" aria-hidden="true">
  {#if broken}
    <span class="letter">{name.slice(0, 1)}</span>
  {:else}
    <img class:gone={still} {src} width={size} height={size} alt="" loading="lazy" decoding="async" referrerpolicy="no-referrer" onload={loaded} onerror={() => (broken = true)} />
    {#if still}<canvas bind:this={canvas}></canvas>{/if}
  {/if}
</span>

<style>
  .pp { position: relative; display: inline-grid; grid-template: minmax(0, 1fr) / minmax(0, 1fr); place-items: center; width: var(--pp); height: var(--pp); flex: none; overflow: hidden; }
  /* Fitted to the square (a small picture grows, a wide or tall one shrinks), its shape kept, centred.
     The track is definite and both sides are capped, so a tall picture never grows past the box. */
  img { grid-area: 1 / 1; width: 100%; height: 100%; max-width: var(--pp); max-height: var(--pp); object-fit: contain; }
  canvas { grid-area: 1 / 1; max-width: 100%; max-height: 100%; }
  img.gone { position: absolute; width: 1px; height: 1px; opacity: 0; pointer-events: none; }
  .letter { display: grid; place-items: center; width: 70%; height: 70%; border: 1px solid var(--border); border-radius: var(--radius);
    color: var(--dim); font-weight: 600; font-size: calc(var(--pp) * .34); text-transform: uppercase; }
</style>
