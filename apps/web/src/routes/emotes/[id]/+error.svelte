<script lang="ts">
  // Shown instead of the emote page when there is no such emote (a real 404) or the API can't be reached.
  import { invalidateAll } from '$app/navigation';
  import { page } from '$app/state';
  import Icon from '$lib/components/Icon.svelte';
  import Problem from '$lib/components/Problem.svelte';
  import { causeOfStatus, problemTitle } from '$lib/components/problem';
  import State from '$lib/components/State.svelte';
  import ColumnLayout from '$lib/shell/ColumnLayout.svelte';

  const missing = $derived(page.status === 404);
</script>

<svelte:head>
  <title>{missing ? 'Emote not found - cyex.tv' : problemTitle(causeOfStatus(page.status))}</title>
</svelte:head>

<ColumnLayout top>
  {#if missing}
    <div class="missing">
      <a class="back" href="/search"><Icon name="arrow-left" />All emotes</a>
      <State level={1} role="status" title="Emote not found.">
        It may have been removed or deleted, or the link may be wrong. Private emotes only open for
        their creator until they’re reviewed.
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
  .back { justify-self: start; display: inline-flex; align-items: center; gap: 8px; min-height: 40px; color: var(--muted); font-size: var(--t-small); }
  @media (hover: hover) { .back:hover { color: var(--text); } }
</style>
