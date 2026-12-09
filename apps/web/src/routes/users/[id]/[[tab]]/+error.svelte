<script lang="ts">
  // Shown instead of a profile when there is no such account (a real 404) or the API can't be reached.
  import { invalidateAll } from '$app/navigation';
  import { page } from '$app/state';
  import Problem from '$lib/components/Problem.svelte';
  import { causeOfStatus, problemTitle } from '$lib/components/problem';
  import State from '$lib/components/State.svelte';
  import ColumnLayout from '$lib/shell/ColumnLayout.svelte';

  const missing = $derived(page.status === 404);
</script>

<svelte:head>
  <title>{missing ? 'Profile not found - cyex.tv' : problemTitle(causeOfStatus(page.status))}</title>
</svelte:head>

<ColumnLayout>
  <div class="pad">
    {#if missing}
      <State level={1} role="status" title="Profile not found.">
        This account doesn’t exist or has been deleted. Check the link, or browse emotes instead.
        {#snippet actions()}
          <a class="btn btn-s btn-primary" href="/search">Browse emotes</a>
        {/snippet}
      </State>
    {:else}
      <Problem cause={causeOfStatus(page.status)} level={1} onretry={() => invalidateAll()} />
    {/if}
  </div>
</ColumnLayout>

<style>
  .pad { padding-top: var(--rail-gap); }
</style>
