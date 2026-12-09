<script lang="ts">
  // Shown instead of the event page when there is no such public event (a real 404) or the API can't be reached.
  import { invalidateAll } from '$app/navigation';
  import { page } from '$app/state';
  import Problem from '$lib/components/Problem.svelte';
  import { causeOfStatus, problemTitle } from '$lib/components/problem';
  import State from '$lib/components/State.svelte';
  import ColumnLayout from '$lib/shell/ColumnLayout.svelte';

  const missing = $derived(page.status === 404);
</script>

<svelte:head>
  <title>{missing ? 'Event not found - cyex.tv' : problemTitle(causeOfStatus(page.status))}</title>
</svelte:head>

<ColumnLayout top>
  {#if missing}
    <div class="missing">
      <State level={1} role="status" title="Event not found.">
        The link may be wrong, or the event isn’t public yet.
        {#snippet actions()}
          <a class="btn btn-s btn-primary" href="/search">Browse emotes</a>
          <a class="btn btn-s" href="/">Home</a>
        {/snippet}
      </State>
    </div>
  {:else}
    <Problem cause={causeOfStatus(page.status)} level={1} onretry={() => invalidateAll()} />
  {/if}
</ColumnLayout>

<style>
  .missing { display: grid; gap: 16px; min-height: 50svh; align-content: start; padding-bottom: 40px; }
</style>
