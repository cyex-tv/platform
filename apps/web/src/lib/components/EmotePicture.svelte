<script lang="ts">
  // An emote's picture as every list shows it: animated emotes play, no hover needed (unless the
  // reader paused them: still until the tile is hovered or focused, see below). Under
  // reduced motion the still first frame shows instead, picked in script from the site's setting
  // (Settings → Appearance; on "System" the matchMedia patch in app.html follows the OS live). The
  // server renders the moving file. Once mounted the file for the screen is picked in script too,
  // with no srcset and no <picture><source media>: Chromium kept every removed page that showed
  // one in memory (see `pictureFor`). A still may be its AVIF twin instead (`stillAvif`), with one
  // fall back to the WebP if that fails. Lazy and async by default, so only pictures near the screen
  // load and decoding never blocks the page.
  import type { Action } from 'svelte/action';
  import { avifFailed, hasStill, pictureFor, size, type Picture } from '$lib/emote';
  import { avifSupported } from '$lib/avif-support';
  import { reduced } from '$lib/cosmetics/reduced.svelte';
  import { display } from '$lib/dpr.svelte';
  import { pauseEmotes } from '$lib/shell/pause-emotes.svelte';

  type Props = {
    emote: Picture;
    /** The shown CSS width in px; left out, the files are picked by density (1x, 2x, 4x). */
    shown?: number;
    eager?: boolean;
    alt?: string;
    class?: string;
    /** Run on the <img> (e.g. a fade-in once loaded). */
    use?: Action<HTMLImageElement>;
  };
  let { emote: e, shown, eager = false, alt = '', class: cls = '', use = () => {} }: Props = $props();

  const dims = $derived(size(e));
  const still = $derived(hasStill(e));
  // "Pause animated emotes" (Settings → Appearance) holds the still until the emote's tile (its
  // nearest link or button, else the picture itself) is hovered or focused; reduced motion never plays.
  let img: HTMLImageElement | undefined = $state();
  let awake = $state(false);
  $effect(() => {
    if (!img || !pauseEmotes.on || !still) return;
    const host = img.closest<HTMLElement>('a, button') ?? img;
    const on = () => (awake = true);
    const off = () => (awake = host.matches(':focus-within'));
    host.addEventListener('pointerenter', on);
    host.addEventListener('pointerleave', off);
    host.addEventListener('focusin', on);
    host.addEventListener('focusout', off);
    return () => {
      host.removeEventListener('pointerenter', on);
      host.removeEventListener('pointerleave', off);
      host.removeEventListener('focusin', on);
      host.removeEventListener('focusout', off);
      awake = false;
    };
  });
  const frozen = $derived(still && (reduced.on || (pauseEmotes.on && !awake)));
  // Asked once, when the picture is made: a still takes its AVIF if the browser does and the files list
  // one, and keeps that choice (no src swap after a load began). Never reactive on purpose.
  const avif = avifSupported();
  const pic = $derived(pictureFor(e, display.dpr, frozen, shown, avif));
</script>

<img
  bind:this={img}
  class={cls}
  src={pic.src}
  srcset={pic.srcset}
  sizes={pic.srcset && shown ? `${shown}px` : undefined}
  width={dims.width}
  height={dims.height}
  {alt}
  loading={eager ? 'eager' : 'lazy'}
  decoding="async"
  data-still={still ? '' : undefined}
  onerror={(ev) => avifFailed(ev, pic.fallback)}
  use:use
/>
