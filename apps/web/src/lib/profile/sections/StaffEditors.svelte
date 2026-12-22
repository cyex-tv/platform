<script lang="ts">
  // Someone else's editors, read-only, for staff with only accounts.view_private (ManageEditors;
  // staff with editors.manage_any get the full Editors page there): who edits the account and what
  // each may do (accountEditors, which the API allows with that permission), no controls. Where the
  // API refuses the full list (the owners' accounts, or one ranked at or above yours) it falls back
  // to the public names.
  import Avatar from '$lib/components/Avatar.svelte';
  import Section from '$lib/components/Section.svelte';
  import State from '$lib/components/State.svelte';
  import { useToolButtons } from '$lib/components/btn';
  import { clean } from '$lib/format';
  import type { EditorPermission } from '$lib/gql/graphql';
  import { permissionLabels } from '$lib/tool/editors';
  import PageHead from '$lib/tool/PageHead.svelte';
  import { editorsOf, profileOf } from '../data.svelte';

  let { accountId, name }: { accountId: string; name: string } = $props();
  useToolButtons();

  type Row = { id: string; displayName: string; avatar?: string | null; permissions?: readonly EditorPermission[] };
  let names = $state<Row[] | null>(null);
  let failed = $state(false);
  $effect(() => {
    const id = accountId;
    names = null;
    failed = false;
    editorsOf(id, false)
      .then((list): Row[] => list.map((e) => ({ ...e.account, permissions: e.permissions })))
      .catch(() => profileOf(id).then((p): Row[] => p?.editors ?? []))
      .then((rows) => {
        if (id === accountId) names = rows;
      })
      .catch(() => (failed = true));
  });
</script>

<PageHead title="Editors" line={`Who edits ${clean(name)}’s account. You can look but not change them.`} />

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

<style>
  .list { list-style: none; margin: 0; padding: 0; }
  .list li { display: flex; align-items: center; gap: 10px; min-height: 44px; border-bottom: 1px solid var(--border); font-size: var(--t-small); }
  .list a { font-weight: 600; color: var(--text); }
  .list .perms { margin-left: auto; color: var(--muted); text-align: right; min-width: 0; overflow-wrap: anywhere; }
</style>
