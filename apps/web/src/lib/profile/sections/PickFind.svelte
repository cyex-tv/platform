<script lang="ts">
  // The search of one cosmetics list.
  import Icon from '$lib/components/Icon.svelte';
  let { label, value = $bindable('') }: { label: string; value?: string } = $props();
</script>

<label class="find">
  <span class="sr-only">Search {label}</span>
  <Icon name="search" size={15} />
  <input class="input" type="search" placeholder="Search…" bind:value autocomplete="off" />
</label>

<style>
  .find { position: relative; display: block; width: 200px; }
  .find :global(svg) { position: absolute; left: 10px; top: 50%; translate: 0 -50%; color: var(--muted); pointer-events: none; }
  .input { width: 100%; height: var(--ctl-s, 32px); padding-left: 32px; font-size: var(--t-small); }
  @media (max-width: 639.98px) { .find { flex: 1; width: auto; } }
</style>
