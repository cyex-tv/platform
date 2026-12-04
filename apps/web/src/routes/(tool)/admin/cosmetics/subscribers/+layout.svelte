<script lang="ts">
  // The Subscribers page: open to staff with cosmetics.subscriber_rewards or cosmetics.subscriber_run.
  import type { Snippet } from 'svelte';
  import State from '$lib/components/State.svelte';
  import { can } from '$lib/tool/session.svelte';

  let { children }: { children: Snippet } = $props();
</script>

{#if can('cosmetics.subscriber_rewards') || can('cosmetics.subscriber_run')}
  {@render children()}
{:else}
  <State level={1} role="status" title="Access denied">
    This page requires the <code>cosmetics.subscriber_rewards</code> or <code>cosmetics.subscriber_run</code> permission.
    {#snippet actions()}<a class="ui-btn secondary" href="/admin">Back to admin</a>{/snippet}
  </State>
{/if}
