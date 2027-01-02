<script lang="ts">
  // Find an account by any name it has: the display name or the Twitch or Kick login of any
  // connection, or its account id. One search field with suggestions (the site's account picker:
  // avatar, name, logins); picking one opens its admin page. An exact login also finds a blocked
  // account, which the public search leaves out, so staff can see or lift the block. A link with
  // ?name= still lists everything that matches.
  import { page } from '$app/state';
  import { goto } from '$app/navigation';
  import { fetchWith } from '$lib/api';
  import UserFilter from '$lib/components/UserFilter.svelte';
  import { pastedAccount, searchStaffPeople, topHolders } from '$lib/admin/people';
  import State from '$lib/components/State.svelte';
  import BulkBar from '$lib/admin/BulkBar.svelte';
  import ComposeMessage from '$lib/admin/messages/ComposeMessage.svelte';
  import type { Recipient } from '$lib/admin/messages/messages';
  import { EMPTY, range as pickRange, toggle as pickToggle, type Selection } from '$lib/components/browse/selection';
  import { can } from '$lib/tool/session.svelte';
  import AccountSearch from '$lib/admin/AccountSearch.svelte';
  import Bar from '$lib/admin/ui/Bar.svelte';
  import { count } from '$lib/format';

  let total = $state<number | null>(null);
  const nameQuery = $derived((page.url.searchParams.get('name') ?? '').trim());

  const open = (id: string) => id && goto(`/admin/users/${encodeURIComponent(id)}`);

  // Enter in the field that picked nobody (the field keeps focus then) lists every match.
  function listAll(node: HTMLElement) {
    const key = (e: KeyboardEvent) => {
      const field = e.target as HTMLInputElement;
      const q = field.value?.trim() ?? '';
      if (e.key === 'Enter' && !e.isComposing && document.activeElement === field && [...q].length >= 2) void goto(`/admin/users?name=${encodeURIComponent(q)}`, { keepFocus: true });
    };
    node.addEventListener('keydown', key);
    return () => node.removeEventListener('keydown', key);
  }

  // Ticked rows, for one message to all of them (users.message).
  let sel = $state<Selection>(EMPTY);
  let note = $state('');
  let compose = $state<ComposeMessage>();
  const people = new Map<string, Recipient>();
  const ticked = $derived(new Set(sel.ids));
  // Another search: what was ticked is out of sight, so it goes.
  $effect(() => {
    void nameQuery;
    sel = EMPTY;
    note = '';
  });

  function tick(account: { id: string }, shift: boolean, shown: { id: string; displayName: string; avatar?: string | null }[]) {
    for (const a of shown) people.set(a.id, { id: a.id, name: a.displayName, avatar: a.avatar ?? null });
    const step = shift ? pickRange(sel, shown.map((a) => a.id), account.id) : pickToggle(sel, account.id);
    sel = step.sel;
    note = step.refused ? 'You can select up to 100 at a time.' : '';
  }
  function clear() {
    sel = EMPTY;
    note = '';
  }
  const message = () => compose?.open(sel.ids.flatMap((id) => people.get(id) ?? []));
</script>

<svelte:head><title>Users - Admin - cyex.tv</title></svelte:head>

<Bar title="Users" count={total === null ? null : `${count(total)} ${total === 1 ? 'account' : 'accounts'}`}>
  {#snippet tools()}
    <div class="find" role="search" {@attach listAll}>
      <UserFilter label="Find an account" hideLabel placeholder="Name, login, or account ID…" width="320px" value=""
        search={searchStaffPeople} ids={pastedAccount} onchange={open} top={(signal) => topHolders(signal, fetchWith)} topLabel="Hold the most" />
    </div>
  {/snippet}
</Bar>

{#if nameQuery}
  {#key nameQuery}<AccountSearch query={nameQuery} ontotal={(n) => (total = n)} {ticked} ontick={can('users.message') ? tick : undefined} />{/key}
{:else}
  <State bare title="Search for an account.">Type a name or a Twitch or Kick login, then pick the account to open it. Press Enter to list every match.</State>
{/if}

{#if sel.ids.length && can('users.message')}
  <BulkBar n={sel.ids.length} status={note} onclear={clear}>
    <button class="ui-btn secondary small" type="button" onclick={message}>Message</button>
  </BulkBar>
{/if}

{#if can('users.message')}<ComposeMessage bind:this={compose} onsent={clear} />{/if}

<style>
  .find { flex: 1; min-width: 0; max-width: 360px; }
  @media (max-width: 719.98px) { .find { max-width: none; flex-basis: 100%; } }
</style>
