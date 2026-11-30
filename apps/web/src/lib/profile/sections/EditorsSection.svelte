<script lang="ts">
  // Your profile → Editors (?s=editors, owner only; it was Settings → Editors, /me/editors, until
  // 2026/11/22). Account editors (ADR 0014): the people who work on your sets and channels, with
  // what each one may do and on which sets, and the accounts you edit yourself (Editing for). Find
  // someone by name, pick them, and choose their permissions in the dialog; changing an editor
  // opens the same dialog. Adding starts with the person: suggestions as you type (the site's
  // person search), and picking one opens the dialog. Two flat columns on wide screens.
  import { ApiError, gql } from '$lib/api';
  import Avatar from '$lib/components/Avatar.svelte';
  import IconButton from '$lib/components/IconButton.svelte';
  import Row from '$lib/components/Row.svelte';
  import Section from '$lib/components/Section.svelte';
  import State from '$lib/components/State.svelte';
  import UserFilter from '$lib/components/UserFilter.svelte';
  import { searchPeople, type Person } from '$lib/components/user-filter';
  import { clean, iso } from '$lib/format';
  import type { EditorPermission, EditorsQuery } from '$lib/gql/graphql';
  import { ADD_ACCOUNT_EDITOR, EDITORS, REMOVE_ACCOUNT_EDITOR, UPDATE_ACCOUNT_EDITOR } from '$lib/queries';
  import Confirm from '$lib/tool/Confirm.svelte';
  import EditorDialog from '$lib/tool/EditorDialog.svelte';
  import { ALL_SETS, MAX_EDITORS, effective, effectiveLabels, effectivePhrase, emotePermissionsIdle, grantOn, ownerSetsHref, scopeInput, scopeLabel, scopeOf, type Scope } from '$lib/tool/editors';
  import LoadGate from '$lib/tool/LoadGate.svelte';
  import { loader } from '$lib/tool/loader.svelte';
  import { fail, notify } from '$lib/tool/notices.svelte';
  import PageHead from '$lib/tool/PageHead.svelte';
  import { useToolButtons } from '$lib/components/btn';
  import { session } from '$lib/tool/session.svelte';

  useToolButtons(); // the editor controls are tool buttons, as in Settings

  type Editor = EditorsQuery['accountEditors'][number];

  const L = loader(({ fetch }) => gql(EDITORS, {}, fetch));
  const held = $derived(grantOn([], session.me?.id, session.me?.id));
  const ownSets = $derived((L.data?.mySets ?? []).filter((s) => s.owner?.id === session.me?.id));

  let dialog = $state<EditorDialog>();
  let busyId = $state<string | null>(null);

  // Finding someone: the site's person search, suggestions as you type; you are left out.
  const findPeople = (q: string, signal: AbortSignal) =>
    searchPeople(q, signal).then((found) => found.filter((p) => p.account.id !== session.me?.id));

  const editorById = $derived(new Map((L.data?.accountEditors ?? []).map((e) => [e.account.id, e])));

  function pick(p: Person | null) {
    if (!p) return;
    const existing = editorById.get(p.account.id);
    if (existing) return change(existing);
    dialog?.open(p.account, { permissions: ['EMOTES'], scope: ALL_SETS }, 'add');
  }

  function change(ed: Editor) {
    dialog?.open(ed.account, { permissions: ed.permissions, scope: scopeOf(ed) }, 'edit');
  }

  function describe(err: unknown): string {
    const code = err instanceof ApiError ? err.code : null;
    if (code === 'already_owner') return 'You already have full access to your own account.';
    if (code === 'already_editor') return 'They’re already an editor. Edit their permissions from the list instead.';
    if (code === 'too_many_editors') return `You’ve reached the limit of ${MAX_EDITORS} editors. Remove an editor before adding another.`;
    if (code === 'not_found') return 'That account isn’t available anymore.';
    if (err instanceof ApiError) return err.message;
    return 'Couldn’t save changes. Check your connection and try again.';
  }

  async function save(who: { id: string; displayName: string }, permissions: EditorPermission[], scope: Scope) {
    if (!L.data) return;
    const existing = editorById.get(who.id);
    if (existing) {
      const r = await gql(UPDATE_ACCOUNT_EDITOR, { accountId: who.id, permissions, setIds: scopeInput(scope) });
      const next = r.updateAccountEditor;
      L.set({ ...L.data, accountEditors: L.data.accountEditors.map((x) => (x.account.id === next.account.id ? next : x)) });
      notify(`Saved. ${iso(next.account.displayName)} can now ${effectivePhrase(next)}.`);
    } else {
      const r = await gql(ADD_ACCOUNT_EDITOR, { input: { accountId: who.id, permissions, setIds: scopeInput(scope) } });
      const added = r.addAccountEditor;
      L.set({ ...L.data, accountEditors: [...L.data.accountEditors, added] });
      notify(`Added ${iso(added.account.displayName)} as an editor.`);
    }
  }

  async function remove(ed: Editor) {
    if (!L.data) return;
    busyId = ed.account.id;
    try {
      await gql(REMOVE_ACCOUNT_EDITOR, { accountId: ed.account.id });
      L.set({ ...L.data, accountEditors: L.data.accountEditors.filter((x) => x.account.id !== ed.account.id) });
      notify(`Removed ${iso(ed.account.displayName)} as an editor.`);
    } catch (err) {
      fail(err);
    } finally {
      busyId = null;
    }
  }

  async function leave(ownerId: string, name: string) {
    if (!L.data || !session.me) return;
    busyId = ownerId;
    try {
      await gql(REMOVE_ACCOUNT_EDITOR, { ownerId, accountId: session.me.id });
      L.set({ ...L.data, editorOf: L.data.editorOf.filter((x) => x.account.id !== ownerId) });
      notify(`You no longer edit ${iso(name)}’s account.`);
    } catch (err) {
      fail(err);
    } finally {
      busyId = null;
    }
  }

  const scopeText = (g: { allSets: boolean; setIds: readonly string[] }, sets: readonly { id: string; name: string }[]) =>
    g.allSets ? 'all sets' : scopeLabel(scopeOf(g), sets);
</script>

<PageHead title="Editors" line="People who work on your sets and channels for you. You choose what each one can do and on which sets, and can take it back at any time." />

  <LoadGate source={L} label="Loading editors…">
  {#snippet children(data)}
  {@const editors = data.accountEditors}
  {@const full = editors.length >= MAX_EDITORS}
  <div class="cq"><div class="cols">
  <div class="col">
  <Section title="Your editors" count="{editors.length} / {MAX_EDITORS}">
    {#each editors as ed (ed.account.id)}
      <Row label={clean(ed.account.displayName)}>
        {#snippet media()}<Avatar src={ed.account.avatar} name={ed.account.displayName} size={24} tone="tool" />{/snippet}
        {#snippet hint()}{effectiveLabels(ed)} · {scopeText(ed, ownSets)}{#if ed.grantedBy && ed.grantedBy.id !== session.me?.id} · added by <bdi>{clean(ed.grantedBy.displayName)}</bdi>{/if}{/snippet}
        <IconButton icon="pencil" size="s" label="Edit permissions for {iso(ed.account.displayName)}" onclick={() => change(ed)} />
        <Confirm small label="Remove" confirm="Click again to remove" busy={busyId === ed.account.id} onconfirm={() => remove(ed)} />
      </Row>
    {:else}
      <State bare title="No editors yet">Find a moderator or manager below and choose their permissions.</State>
    {/each}

    {#if full}
      <p class="note">You’ve reached the limit of {MAX_EDITORS} editors. Remove an editor before adding another.</p>
    {:else}
      <div class="find">
        <UserFilter label="Add an editor" placeholder="Search by name…" width="100%" value="" search={findPeople}
          flag={(p) => (editorById.has(p.account.id) ? 'Editor' : null)} onchange={(_, p) => pick(p)} />
        <p class="note">Pick someone to choose their permissions. They must have signed in to cyex.tv at least once.</p>
      </div>
    {/if}
  </Section>

  </div>
  <div class="col">
  <Section title="Editing for" count={data.editorOf.length}>
    {#each data.editorOf as acc (acc.account.id)}
      {@const can = effective(acc)}
      <Row label={clean(acc.account.displayName)}>
        {#snippet media()}<Avatar src={acc.account.avatar} name={acc.account.displayName} size={24} tone="tool" />{/snippet}
        {#snippet hint()}You can {effectivePhrase(acc)}{acc.allSets ? '' : ` · ${acc.setIds.length === 1 ? '1 set' : `${acc.setIds.length} sets`}`}{emotePermissionsIdle(acc) ? '. Uploads and emote management require access to all sets, so they’re disabled' : ''}{/snippet}
        {#if acc.permissions.includes('EMOTES') || acc.permissions.includes('SETS') || acc.permissions.includes('EDITORS')}
          <a class="ui-btn secondary small" href={ownerSetsHref(acc.account.id)}>Sets</a>
        {/if}
        {#if acc.permissions.includes('CHANNELS') || acc.permissions.includes('SETS')}
          <a class="ui-btn secondary small" href="/me/channels#of-{acc.account.id}">Channels</a>
        {/if}
        {#if can.includes('EMOTE_MANAGE')}
          <a class="ui-btn secondary small" href="/users/{encodeURIComponent(acc.account.id)}">Emotes</a>
        {/if}
        {#if can.includes('EMOTE_UPLOAD')}
          <a class="ui-btn secondary small" href="/me/upload?for={encodeURIComponent(acc.account.id)}">Upload</a>
        {/if}
        <Confirm small label="Leave" confirm="Click again to leave" busy={busyId === acc.account.id}
          onconfirm={() => leave(acc.account.id, acc.account.displayName)} />
      </Row>
    {:else}
      <State bare title="You aren’t an editor for anyone yet.">Accounts that add you as an editor will appear here.</State>
    {/each}
  </Section>
  </div>
  </div></div>
  {/snippet}
  </LoadGate>

<EditorDialog bind:this={dialog} {held} sets={ownSets} onsave={save} {describe} />

<style>
  /* Two flat columns from 1240px of content (your editors | editing for: its rows carry up to five buttons), one below. */
  .cq { container-type: inline-size; }
  .cols { display: grid; grid-template-columns: minmax(0, 1fr); }
  .col { min-width: 0; }
  .col + .col > :global(.sec:first-child) { border-top: 1px solid var(--border); }
  @container (min-width: 1240px) {
    /* The hairline sits in the middle of the gutter: 24px of air on each side of it. */
    .cols { grid-template-columns: minmax(0, 1fr) minmax(0, 1fr); column-gap: 0; }
    .col:first-child { padding-right: 24px; }
    .col + .col { padding-left: 24px; border-left: 1px solid var(--border); }
    .col + .col > :global(.sec:first-child) { border-top: 0; }
  }
  /* The search field: its label above it, as wide as the column up to a comfortable 420px. */
  .find { display: grid; gap: 4px; padding: 12px 0 4px; }
  .find :global([data-testid='user-filter']) { display: flex; flex-direction: column; align-items: stretch; gap: 6px; width: min(100%, 420px); }
  .find :global([data-testid='user-filter'] > label) { height: auto; font-size: var(--t-ui); font-weight: 500; color: var(--text); }
  .note { margin: 4px 0 0; font-size: var(--t-small); color: var(--muted); }
</style>
