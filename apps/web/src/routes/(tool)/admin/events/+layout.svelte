<script lang="ts">
  // The events pages: open to staff with events.manage, any finer event permission, events.grant or events.revoke (each tab checks its own).
  import type { Snippet } from 'svelte';
  import State from '$lib/components/State.svelte';
  import { EVENT_PERMISSIONS } from '$lib/admin/permissions';
  import { canAny } from '$lib/tool/can-any';

  let { children }: { children: Snippet } = $props();
</script>

{#if canAny(...EVENT_PERMISSIONS)}
  {@render children()}
{:else}
  <State level={1} role="status" title="Access denied">
    This page requires an events permission: <code>events.view</code>, <code>events.edit</code>, <code>events.grant</code> or another one for events.
    {#snippet actions()}<a class="ui-btn secondary" href="/admin">Back to admin</a>{/snippet}
  </State>
{/if}
