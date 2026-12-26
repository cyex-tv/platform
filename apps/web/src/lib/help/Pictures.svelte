<script lang="ts">
  // An article's pictures, each in the theme the page has: the other one is hidden, and a hidden lazy
  // picture is never fetched. A click opens the full size.
  import type { Picture } from './pictures';
  let { pictures }: { pictures: Picture[] } = $props();
</script>

{#each pictures as p (p.name)}
  <figure style:max-width="{p.width + 2}px">
    {#each ['dark', 'light'] as theme (theme)}
      <a class={theme} href="/help/{p.name}-{theme}.webp" target="_blank" data-sveltekit-reload><img src="/help/{p.name}-{theme}.webp" alt={p.alt} width={p.width} height={p.height} loading="lazy" decoding="async" /></a>
    {/each}
  </figure>
{/each}

<style>
  figure { margin: 18px 0 0; border: 1px solid var(--border-strong); border-radius: var(--radius); overflow: hidden; }
  a { display: block; }
  a:focus-visible { outline-offset: -2px; }
  img { display: block; width: 100%; height: auto; }
  .light, :global(:root[data-theme='light']) .dark { display: none; }
  :global(:root[data-theme='light']) .light { display: block; }
</style>
