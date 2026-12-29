<script lang="ts">
  // /users/<id>/editors: someone else's editors (owner rule 2026/12/22), reached from the Manage
  // editors button under the About panel's Editors, or by address. What it shows (editorsAccess):
  //   grant  an editor holding EDITORS: the Editors page for that account, limited to the
  //          permissions and sets they hold (the API refuses anything wider too);
  //   staff  editors.manage_any: the same page with every permission but the billing ones, each change audited;
  //   view   accounts.view_private only: who edits it and with what, read-only;
  //   owner  your own account: Settings → Editors;
  //   none   everyone else, signed out included: a missing-permissions banner and nothing more
  //          (the API answers accountEditors for them with forbidden anyway).
  import { goto } from '$app/navigation';
  import State from '$lib/components/State.svelte';
  import { clean } from '$lib/format';
  import type { EditorPermission } from '$lib/gql/graphql';
  import { ALL_SETS, grantOn, STAFF_GRANTS, type Scope } from '$lib/tool/editors';
  import { session, signInBack } from '$lib/tool/session.svelte';
  import { editorOf, libraryOf } from '../data.svelte';
  import { editorsAccess, SETTINGS_EDITORS, sectionHref, type Relation } from '../rows';
  import EditorsSection from './EditorsSection.svelte';
  import StaffEditors from './StaffEditors.svelte';

  type Owner = { id: string; name: string; held: ReadonlySet<EditorPermission>; mine: Scope; sets: { id: string; name: string; kind?: string }[] | null; staff: boolean };
  type Props = {
    accountId: string;
    name: string;
    relation: Relation;
    known: boolean;
    /** Your grants couldn't be read, so whether you may manage these editors isn't known. */
    unread?: boolean;
    onretry?: () => void;
  };
  let { accountId, name, relation, known, unread = false, onretry }: Props = $props();

  // Nothing is decided until the session and your grants are in, so an editor never sees the banner flash.
  const access = $derived(known ? editorsAccess(relation) : null);

  $effect(() => {
    if (access === 'owner') void goto(SETTINGS_EDITORS, { replaceState: true });
  });

  let owner = $state<Owner | null>(null);
  let failed = $state(false);
  let attempt = $state(0);
  $effect(() => {
    const id = accountId;
    const who = name;
    const a = access;
    void attempt;
    owner = null;
    failed = false;
    if (a === 'staff') {
      owner = { id, name: who, held: STAFF_GRANTS, mine: ALL_SETS, sets: null, staff: true };
      return;
    }
    if (a !== 'grant') return;
    // Your grant on the account and the sets it covers: what you may hand on.
    Promise.all([editorOf(), libraryOf(id, false)])
      .then(([grants, lib]) => {
        if (id !== accountId) return;
        const g = grants.find((x) => x.account.id === id);
        const sets = lib.sets.map((s) => ({ id: s.id, name: s.name, kind: s.kind }));
        const mine: Scope = g?.allSets === false ? { all: false, ids: sets.map((s) => s.id) } : ALL_SETS;
        owner = { id, name: who, held: grantOn(grants, id, session.me?.id), mine, sets, staff: false };
      })
      .catch(() => {
        if (id === accountId) failed = true;
      });
  });
</script>

{#if access === null || access === 'owner'}
  <State kind="loading" title="Loading…" />
{:else if failed || (unread && access === 'none')}
  <State kind="error" title="Couldn’t load your permissions on this account.">
    {#snippet actions()}<button class="btn btn-s" type="button" onclick={() => (failed ? attempt++ : onretry?.())}>Try again</button>{/snippet}
  </State>
{:else if access === 'none'}
  <State kind="error" title="Missing permissions">
    {#if session.me}
      Only {clean(name)} and the editors they gave the Editors permission can manage this account’s editors.
    {:else}
      Sign in with an account that has the Editors permission on {clean(name)}’s account to manage its editors.
    {/if}
    {#snippet actions()}
      {#if !session.me}<a class="btn btn-s btn-primary" href={signInBack()}>Sign in</a>{/if}
      <a class="btn btn-s" href={sectionHref(accountId, 'active')}>Back to profile</a>
    {/snippet}
  </State>
{:else if access === 'view'}
  <StaffEditors {accountId} {name} />
{:else if owner}
  {#key owner}<EditorsSection {owner} />{/key}
{:else}
  <State kind="loading" title="Loading…" />
{/if}
