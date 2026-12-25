<script lang="ts">
  // The paint studio inside the admin pages: needs cosmetics.manage or cosmetics.paints and saves to the live API. A
  // paint opened from the list is edited (saving updates it); a paint made here is saved as new,
  // and the studio goes on to the next new one, so the address stays "new paint".
  import State from '$lib/components/State.svelte';
  import { forgetCatalog } from '$lib/cosmetics/store.svelte';
  import Bar from '$lib/admin/ui/Bar.svelte';
  import { notify } from '$lib/tool/notices.svelte';
  import { canAny } from '$lib/tool/can-any';
  import { apiBackend, type SavedPaint } from './backend';
  import PaintStudio from './PaintStudio.svelte';

  let { paintId = null }: { paintId?: string | null } = $props();
  const backend = apiBackend();
  const editing = $derived(Boolean(paintId));

  function saved(s: SavedPaint) {
    forgetCatalog();
    notify(`${s.paint.name} saved.`);
  }
</script>

<svelte:head><title>{editing ? 'Edit paint' : 'New paint'} - Paints - Admin - cyex.tv</title></svelte:head>

{#if !canAny('cosmetics.manage', 'cosmetics.paints')}
  <State level={1} role="status" title="No access here.">
    Creating or editing paints requires the cosmetics.paints permission.
    {#snippet actions()}<a class="ui-btn secondary" href="/admin/cosmetics/paints">Back to paints</a>{/snippet}
  </State>
{:else}
  <Bar title={editing ? 'Edit paint' : 'New paint'} back={{ href: '/admin/cosmetics/paints', label: 'Paints' }} />
  <PaintStudio {backend} {paintId} onsaved={saved} />
{/if}
