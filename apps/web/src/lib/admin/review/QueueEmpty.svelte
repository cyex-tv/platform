<script lang="ts">
  import State from '$lib/components/State.svelte';

  let { filtered, resolved, tab, onclear }: { filtered: boolean; resolved: boolean; tab: string; onclear: () => void } = $props();
</script>

{#if filtered}
  <State title="Nothing matches.">
    No uploads in this tab match that search or those filters.
    {#snippet actions()}<button class="ui-btn secondary" type="button" onclick={onclear}>Clear filters</button>{/snippet}
  </State>
{:else if resolved}
  <State title="No resolved uploads yet.">Approved and rejected uploads appear here.</State>
{:else if tab === 'personal'}
  <State title="Nothing waiting for personal use.">Approved uploads appear here until reviewed for personal use.</State>
{:else}
  <State title="Nothing waiting.">New uploads appear here.</State>
{/if}
