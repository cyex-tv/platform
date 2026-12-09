<script lang="ts">
  let { values, current, set, label }: { values: { value: string; label: string }[]; current: string; set: (v: string) => void; label: string } = $props();
</script>

<span class="picks" role="group" aria-label={label}>
  {#each values as p (p.value)}
    <button class="ui-btn secondary small pick" type="button" aria-pressed={current === p.value} onclick={() => set(p.value)}>{p.label}</button>
  {/each}
</span>

<style>
  .picks { display: flex; flex-wrap: wrap; gap: 4px; }
  .pick { min-width: 0; padding: 0 10px; font-variant-numeric: tabular-nums; }
  .pick[aria-pressed='true'] { color: var(--accent-text); background: var(--accent-dim); border-color: var(--accent-border); }
</style>
