<script lang="ts">
  // A button at the bottom middle of the window that takes you down to the offers. It is there while
  // they start below what you can see, and goes once they are in view.
  import Icon from '$lib/components/Icon.svelte';
  import { stillNow } from '$lib/media.svelte';

  /** `to`: the section to go to, which takes the focus (give it tabindex -1). */
  let { to, label }: { to: HTMLElement | undefined; label: string } = $props();
  let below = $state(false);

  $effect(() => {
    if (!to || !('IntersectionObserver' in window)) return;
    // In view: it reaches a good way up the window, so that an offer can be seen and not only the line over it.
    const io = new IntersectionObserver((seen) => {
      const e = seen[seen.length - 1];
      below = !e.isIntersecting && e.boundingClientRect.top > 0;
    }, { rootMargin: '0px 0px -40% 0px' });
    io.observe(to);
    return () => io.disconnect();
  });
  function go() {
    to?.scrollIntoView({ behavior: stillNow() ? 'auto' : 'smooth', block: 'start' });
    to?.focus({ preventScroll: true });
  }
</script>

<div class="cue" class:on={below}>
  <button class="btn btn-s" type="button" tabindex={below ? undefined : -1} aria-hidden={below ? undefined : 'true'} onclick={go}>{label}<Icon name="arrow-down" size={16} /></button>
</div>

<style>
  .cue { position: fixed; left: 0; right: 0; bottom: calc(20px + env(safe-area-inset-bottom, 0px)); z-index: var(--z-panel); display: flex; justify-content: center; visibility: hidden; opacity: 0; transform: translateY(8px); pointer-events: none;
    transition: opacity var(--base, .2s) ease-out, transform var(--base, .2s) var(--ease), visibility 0s .2s; }
  .on { visibility: visible; opacity: 1; transform: none; transition-delay: 0s; }
  .on button { pointer-events: auto; }
  button { background: var(--elevated); border-color: var(--border-strong); box-shadow: var(--shadow-pop); }
  button :global(svg) { color: var(--accent-text); }
  @media (prefers-reduced-motion: reduce) { :global(html:not([data-motion='full'])) .cue { transform: none; transition: none; } }
  :global(html[data-motion='reduce']) .cue { transform: none; transition: none; }
</style>
