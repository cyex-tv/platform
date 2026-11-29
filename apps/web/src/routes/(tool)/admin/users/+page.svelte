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
  import AccountSearch from '$lib/admin/AccountSearch.svelte';
  import Bar from '$lib/admin/ui/Bar.svelte';
  import { count } from '$lib/format';

  let total = $state<number | null>(null);
  const nameQuery = $derived((page.url.searchParams.get('name') ?? '').trim());

  const open = (id: string) => id && goto(`/admin/users/${encodeURIComponent(id)}`);
</script>

<svelte:head><title>Users - Admin - cyex.tv</title></svelte:head>

<Bar title="Users" count={total === null ? null : `${count(total)} ${total === 1 ? 'account' : 'accounts'}`}>
  {#snippet tools()}
    <div class="find" role="search">
      <UserFilter label="Find an account" hideLabel placeholder="Name, login, or account ID…" width="320px" value=""
        search={searchStaffPeople} ids={pastedAccount} onchange={open} top={(signal) => topHolders(signal, fetchWith)} topLabel="Hold the most" />
    </div>
  {/snippet}
</Bar>

{#if nameQuery}
  {#key nameQuery}<AccountSearch query={nameQuery} ontotal={(n) => (total = n)} />{/key}
{:else}
  <State bare title="Search for an account.">Type a name or a Twitch or Kick login, then pick the account to open it.</State>
{/if}

<style>
  .find { flex: 1; min-width: 0; max-width: 360px; }
  @media (max-width: 719.98px) { .find { max-width: none; flex-basis: 100%; } }
</style>
