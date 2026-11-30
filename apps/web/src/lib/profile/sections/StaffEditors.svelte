<script lang="ts">
  // Someone else's profile → Editors (?s=editors), for staff. With editors.manage_any it is the
  // admin account page's editors panel (list, add, change permissions, remove, each audited by
  // the API as a staff action). With only accounts.view_private it is read-only: who edits the
  // account and what each may do (accountEditors, which the API allows with that permission), no
  // controls. Where the API refuses the full list (the owners' accounts, or one ranked at or
  // above yours) it falls back to the public names.
  import AccountEditorsPanel from '$lib/admin/AccountEditorsPanel.svelte';
  import Avatar from '$lib/components/Avatar.svelte';
  import Section from '$lib/components/Section.svelte';
  import State from '$lib/components/State.svelte';
  import { useToolButtons } from '$lib/components/btn';
  import { clean } from '$lib/format';
  import type { EditorPermission } from '$lib/gql/graphql';
  import { permissionLabels } from '$lib/tool/editors';
  import PageHead from '$lib/tool/PageHead.svelte';
  import { editorsOf, profileOf } from '../data.svelte';

  let { accountId, name, canManage = false }: { accountId: string; name: string; canManage?: boolean } = $props();
  useToolButtons();

  type Row = { id: string; displayName: string; avatar?: string | null; permissions?: readonly EditorPermission[] };
  let names = $state<Row[] | null>(null);
  let failed = $state(false);
  $effect(() => {
    const id = accountId;
    names = null;
    failed = false;
    if (canManage) return;
    editorsOf(id, false)
      .then((list): Row[] => list.map((e) => ({ ...e.account, permissions: e.permissions })))
      .catch(() => profileOf(id).then((p): Row[] => p?.editors ?? []))
      .then((rows) => {
        if (id === accountId) names = rows;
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
          <li><Avatar src={e.avatar} name={e.displayName} size={24} tone="tool" /><a href="/users/{encodeURIComponent(e.id)}"><bdi>{clean(e.displayName)}</bdi></a>{#if e.permissions}<span class="perms">{permissionLabels(e.permissions)}</span>{/if}</li>
        {/each}
      </ul>
    {/if}
  </Section>
{/if}

<style>
  .list { list-style: none; margin: 0; padding: 0; }
  .list li { display: flex; align-items: center; gap: 10px; min-height: 44px; border-bottom: 1px solid var(--border); font-size: var(--t-small); }
  .list a { font-weight: 600; color: var(--text); }
  .list .perms { margin-left: auto; color: var(--muted); text-align: right; min-width: 0; overflow-wrap: anywhere; }
</style>
