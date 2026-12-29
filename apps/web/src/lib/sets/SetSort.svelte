<script lang="ts">
  // The sort choice for a set's emotes, shared by the public set page and the editor. Reads the
  // remembered choice once mounted, so the server render and the first paint match.
  import { onMount } from 'svelte';
  import { loadSort, saveSort, SET_SORTS, type SetSort } from './sort';

  type Props = { value: SetSort; onchange: (by: SetSort) => void; class?: string; disabled?: boolean; title?: string };
  let { value, onchange, class: cls = '', disabled = false, title }: Props = $props();

  onMount(() => {
    const kept = loadSort();
    if (kept !== value) onchange(kept);
  });
</script>

<select class={['set-sort', cls]} aria-label="Sort emotes" {value} {disabled} {title} onchange={(e) => { const by = e.currentTarget.value as SetSort; saveSort(by); onchange(by); }}>
  {#each SET_SORTS as o (o.value)}<option value={o.value}>{o.label}</option>{/each}
</select>

<style>
  /* The browser's own arrow sits right at the edge: ours keeps the same distance as in .ui-input. */
  .set-sort { appearance: none; padding-right: 34px; cursor: pointer;
    background-image: url("data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 24 24' fill='none' stroke='%239fa1a9' stroke-width='2' stroke-linecap='round' stroke-linejoin='round'%3E%3Cpath d='m6 9 6 6 6-6'/%3E%3C/svg%3E");
    background-repeat: no-repeat; background-position: right 12px center; background-size: 14px; }
  @media (forced-colors: active) { .set-sort { appearance: auto; padding-right: 12px; background-image: none; } }
</style>
