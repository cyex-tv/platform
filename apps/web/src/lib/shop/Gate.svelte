<script lang="ts">
  // An admin page that needs one permission (or, with `any`, one of several): without it, the same "No access" state the admin gate
  // uses (the rail only lists what you may open, but an address can be typed).
  import type { Snippet } from 'svelte';
  import State from '$lib/components/State.svelte';
  import { can } from '$lib/tool/session.svelte';

  let { permission, any = [], children }: { permission: string; any?: string[]; children: Snippet } = $props();
</script>

{#if can(permission) || any.some((p) => can(p))}
  {@render children()}
{:else}
  <State level={1} role="status" title="Access denied">
    This page requires the <code>{permission}</code> permission.
    {#snippet actions()}<a class="ui-btn secondary" href="/admin">Back to admin</a>{/snippet}
  </State>
{/if}
