<script lang="ts">
  // The sort choice for a set's emotes, shared by the public set page and the editor. Reads the
  // remembered choice once mounted, so the server render and the first paint match.
  import { onMount } from 'svelte';
  import { loadSort, saveSort, SET_SORTS, type SetSort } from './sort';

  type Props = { value: SetSort; onchange: (by: SetSort) => void; class?: string };
  let { value, onchange, class: cls = '' }: Props = $props();

  onMount(() => {
    const kept = loadSort();
    if (kept !== value) onchange(kept);
  });
</script>

<select class={cls} aria-label="Sort emotes" {value} onchange={(e) => { const by = e.currentTarget.value as SetSort; saveSort(by); onchange(by); }}>
  {#each SET_SORTS as o (o.value)}<option value={o.value}>{o.label}</option>{/each}
</select>
