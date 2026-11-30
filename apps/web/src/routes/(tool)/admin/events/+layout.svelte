<script lang="ts">
  // The events pages: open to staff with events.manage, events.grant or events.revoke (each tab checks its own).
  import type { Snippet } from 'svelte';
  import State from '$lib/components/State.svelte';
  import { can } from '$lib/tool/session.svelte';

  let { children }: { children: Snippet } = $props();
</script>

{#if can('events.manage') || can('events.grant') || can('events.revoke')}
  {@render children()}
{:else}
  <State level={1} role="status" title="Access denied">
    This page requires the <code>events.manage</code>, <code>events.grant</code> or <code>events.revoke</code> permission.
    {#snippet actions()}<a class="ui-btn secondary" href="/admin">Back to admin</a>{/snippet}
  </State>
{/if}
