<script lang="ts">
  // Someone else's profile → Editors (?s=editors), for staff. With editors.manage_any it is the
  // admin account page's editors panel (list, add, change permissions, remove, each audited by
  // the API as a staff action). With only users.view it is read-only: the names of who edits the
  // account (the public list), no permissions and no controls.
  import AccountEditorsPanel from '$lib/admin/AccountEditorsPanel.svelte';
  import Avatar from '$lib/components/Avatar.svelte';
  import Section from '$lib/components/Section.svelte';
  import State from '$lib/components/State.svelte';
  import { useToolButtons } from '$lib/components/btn';
  import { clean } from '$lib/format';
  import PageHead from '$lib/tool/PageHead.svelte';
  import { profileOf } from '../data.svelte';

  let { accountId, name, canManage = false }: { accountId: string; name: string; canManage?: boolean } = $props();
  useToolButtons();

  let names = $state<{ id: string; displayName: string; avatar?: string | null }[] | null>(null);
  let failed = $state(false);
  $effect(() => {
    const id = accountId;
    names = null;
    failed = false;
    if (canManage) return;
    profileOf(id)
      .then((p) => {
        if (id === accountId) names = p?.editors ?? [];
      })
      .catch(() => (failed = true));
  });
</script>

<PageHead title="Editors" line={canManage ? `Who edits ${clean(name)}’s account. You can change them on their behalf; each change is audited.` : `Who edits ${clean(name)}’s account. You can look but not change them.`} />

{#if canManage}
  <AccountEditorsPanel {accountId} {name} />
{:else}
  <Section title="Editors" count={names?.length}>
    {#if failed}
      <State bare kind="error" title="Couldn’t load editors" />
    {:else if !names}
      <State bare kind="loading" title="Loading editors…" />
    {:else if names.length === 0}
      <State bare title="No editors">Nobody edits this account.</State>
    {:else}
      <ul class="list" aria-label="Editors">
        {#each names as e (e.id)}
          <li><Avatar src={e.avatar} name={e.displayName} size={24} tone="tool" /><a href="/users/{encodeURIComponent(e.id)}"><bdi>{clean(e.displayName)}</bdi></a></li>
        {/each}
      </ul>
    {/if}
  </Section>
{/if}

<style>
  .list { list-style: none; margin: 0; padding: 0; }
  .list li { display: flex; align-items: center; gap: 10px; min-height: 44px; border-bottom: 1px solid var(--border); font-size: var(--t-small); }
  .list a { font-weight: 600; color: var(--text); }
</style>
