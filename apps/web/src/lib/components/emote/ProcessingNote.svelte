<script lang="ts">
  // In the picture's place while an emote's files are being made: a turning ring and a line. The
  // page looks for the files by itself (processing.svelte.ts), so there is nothing to press.
  import type { Processing } from './processing.svelte';
  let { state }: { state: Processing } = $props();
</script>

<div class="making" role="status" data-testid="emote-processing">
  {#if !state.gaveUp}<span class="ring" aria-hidden="true"></span>{/if}
  <p><strong>Processing emote</strong>{state.gaveUp ? 'It’s taking unusually long. Come back a little later.' : state.slow ? 'Taking longer than usual. It shows up here once it’s ready.' : 'It shows up here in a few seconds.'}</p>
</div>

<style>
  .making { display: grid; justify-items: center; gap: 14px; color: var(--muted); font-size: var(--t-small); text-align: center; }
  .ring { width: 28px; height: 28px; border: 2.5px solid var(--border-strong); border-top-color: var(--accent-text); border-radius: 50%; animation: ui-spin .8s linear infinite; }
  p { margin: 0; display: grid; gap: 2px; }
  strong { color: var(--text); font-weight: 600; }
  @keyframes ui-spin { to { rotate: 360deg; } }
  @media (prefers-reduced-motion: reduce) { :global(html:not([data-motion='full'])) .ring { animation: none; } }
</style>
