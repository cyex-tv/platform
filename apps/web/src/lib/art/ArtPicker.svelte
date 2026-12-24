<script lang="ts">
  // Only while the 3D looks are being compared (`?art=…`): switches all of them on the page at once.
  import { art, ART_STYLES } from './style.svelte';
</script>

{#if art.comparing}
  <div class="pick" role="group" aria-label="3D style">
    {#each ART_STYLES as s (s.id)}
      <button type="button" aria-pressed={art.current === s.id} onclick={() => art.pick(s.id)}>{s.label}</button>
    {/each}
  </div>
{/if}

<style>
  .pick { position: fixed; z-index: 90; left: 50%; bottom: max(16px, env(safe-area-inset-bottom)); translate: -50% 0; display: flex; gap: 4px; padding: 4px;
    background: var(--elevated); border: 1px solid var(--border-strong); border-radius: 6px; box-shadow: 0 8px 24px rgb(0 0 0 / .35); }
  button { height: 36px; padding: 0 14px; border: 0; border-radius: 3px; background: none; color: var(--muted); font: 600 14px/1 inherit; font-family: inherit; white-space: nowrap; cursor: pointer; }
  button:hover { background: var(--surface-hover); color: var(--text); }
  button[aria-pressed='true'] { background: var(--accent-dim); color: var(--accent-text); }
  @media (max-width: 480px) { button { padding: 0 10px; font-size: 13px; } }
</style>
