<script lang="ts">
  // An account's editors for staff with editors.manage_any: who edits it and with what, and
  // adding, changing and removing them on the owner's behalf (accountEditors, addAccountEditor,
  // updateAccountEditor and removeAccountEditor with ownerId). The API audits each change as a
  // staff action. Adding starts with the person (the staff account search, suggestions as you
  // type); picking one opens the Editors page's permissions dialog, and the pencil on a row opens
  // the same dialog with what they hold. The billing permissions are left out: only the owner gives them. Their sets stay as they are (the dialog has no set picker
  // here); someone new works on every set.
  import PanelState from './ui/PanelState.svelte';
  import { ApiError, gql } from '$lib/api';
  import type { AccountEditorsQuery, EditorPermission } from '$lib/gql/graphql';
  import IconButton from '$lib/components/IconButton.svelte';
  import UserFilter from '$lib/components/UserFilter.svelte';
  import type { Person } from '$lib/components/user-filter';
  import { searchStaffPeople } from './people';
  import { ACCOUNT_EDITORS, ADD_ACCOUNT_EDITOR, REMOVE_ACCOUNT_EDITOR, UPDATE_ACCOUNT_EDITOR } from '$lib/queries';
  import { clean, count, iso } from '$lib/format';
  import { shownLogin } from '$lib/shown-login';
  import Box from './ui/Box.svelte';
  import Confirm from '$lib/tool/Confirm.svelte';
  import EditorDialog from '$lib/tool/EditorDialog.svelte';
  import { fail, notify } from '$lib/tool/notices.svelte';
  import { ALL_SETS, notRemoved, permissionLabels, permissionPhrase, MAX_EDITORS, STAFF_GRANTS } from '$lib/tool/editors';

  type Row = AccountEditorsQuery['accountEditors'][number];
  let { accountId, name }: { accountId: string; name: string } = $props();

  let rows = $state<Row[] | null>(null);
  let problem = $state(false);
  let busy = $state<string | null>(null);
  let dialog = $state<EditorDialog>();
  let seq = 0;

  async function load() {
    const mine = ++seq;
    problem = false;
    try {
      const r = (await gql(ACCOUNT_EDITORS, { accountId })).accountEditors;
      if (mine === seq) rows = r;
    } catch {
      if (mine === seq) problem = true;
    }
  }
  $effect(() => {
    void accountId;
    rows = null;
    load();
  });

  // The owner isn't offered: they hold everything on their own account.
  const findPeople = (q: string, signal: AbortSignal) =>
    searchStaffPeople(q, signal).then((found) => found.filter((p) => p.account.id !== accountId));

  /** Who was picked last, with the login the search showed. */
  let picked: Person | null = null;

  function pick(p: Person | null) {
    if (!p) return;
    picked = p;
    const existing = rows?.find((r) => r.account.id === p.account.id);
    if (existing) return change(existing);
    dialog?.open(p.account, { permissions: ['EMOTES'], scope: ALL_SETS }, 'add');
  }

  function change(row: Row) {
    dialog?.open(row.account, { permissions: row.permissions, scope: ALL_SETS }, 'edit');
  }

  function describe(err: unknown): string {
    const code = err instanceof ApiError ? err.code : null;
    if (code === 'already_owner') return `${clean(name)} already has full access to their own account.`;
    if (code === 'already_editor') return 'They’re already an editor. Edit their permissions from the list instead.';
    if (code === 'too_many_editors') return `${clean(name)} has reached the limit of ${MAX_EDITORS} editors.`;
    if (code === 'not_found') return 'That account isn’t available anymore. Search for them again and pick them.';
    if (err instanceof ApiError) return err.message;
    return 'Couldn’t save changes. Check your connection and try again.';
  }

  async function save(who: { id: string; displayName: string }, permissions: EditorPermission[]) {
    const existing = rows?.find((r) => r.account.id === who.id);
    if (existing) {
      const r = (await gql(UPDATE_ACCOUNT_EDITOR, { ownerId: accountId, accountId: who.id, permissions })).updateAccountEditor;
      rows = (rows ?? []).map((x) => (x.account.id === who.id ? { ...x, permissions: r.permissions } : x));
      notify(`Saved. ${iso(r.account.displayName)} can now ${permissionPhrase(r.permissions)} on ${iso(name)}’s account.`);
    } else {
      const r = (await gql(ADD_ACCOUNT_EDITOR, { input: { ownerId: accountId, accountId: who.id, ...(picked?.account.id === who.id && shownLogin(picked.identities[0])), permissions } })).addAccountEditor;
      rows = [...(rows ?? []), r];
      notify(`Added ${iso(r.account.displayName)} as an editor for ${iso(name)}.`);
    }
  }

  async function remove(row: Row) {
    busy = row.account.id;
    try {
      if (!(await gql(REMOVE_ACCOUNT_EDITOR, { ownerId: accountId, accountId: row.account.id })).removeAccountEditor) throw new Error(notRemoved(row.account.displayName));
      rows = (rows ?? []).filter((x) => x.account.id !== row.account.id);
      notify(`Removed ${iso(row.account.displayName)} as an editor for ${iso(name)}.`);
    } catch (err) {
      fail(err);
    } finally {
      busy = null;
    }
  }
</script>

<Box title="Editors" count={rows ? count(rows.length) : null}>
  {#if problem || !rows}
    <PanelState problem={problem} what="editors" onretry={load} />
  {:else}
    {#if rows.length}
      <ul class="ui-list">
        {#each rows as r (r.account.id)}
          <li class="row">
            <span class="what">
              <a href="/admin/users/{encodeURIComponent(r.account.id)}"><bdi>{clean(r.account.displayName)}</bdi></a>
              <span class="ui-hint">{permissionLabels(r.permissions)}</span>
            </span>
            <span class="acts">
              <IconButton icon="pencil" size="s" label="Edit permissions for {iso(r.account.displayName)}" disabled={busy !== null} onclick={() => change(r)} />
              <Confirm small label="Remove" confirm="Click again to remove" busy={busy === r.account.id} onconfirm={() => remove(r)} />
            </span>
          </li>
        {/each}
      </ul>
    {:else}
      <p class="box-none">No editors.</p>
    {/if}
    {#if rows.length < MAX_EDITORS}
      <div class="add">
        <UserFilter label="Add an editor" hideLabel placeholder="Add an editor: find an account…" width="280px" value="" search={findPeople}
          flag={(p) => (rows?.some((r) => r.account.id === p.account.id) ? 'Editor' : null)} onchange={(_, p) => pick(p)} />
      </div>
    {/if}
  {/if}
</Box>

<EditorDialog bind:this={dialog} held={STAFF_GRANTS} staff sets={null} onsave={save} {describe} />

<style>
  .row { flex-wrap: wrap; }
  .what { display: grid; flex: 1; min-width: 0; }
  .what a { display: block; min-height: 22px; line-height: 22px; font-weight: 600; font-size: var(--t-small); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .what .ui-hint { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .acts { display: flex; align-items: center; gap: 6px; }
  .add { padding: 12px 0 10px; border-top: 1px solid var(--border); }
</style>
