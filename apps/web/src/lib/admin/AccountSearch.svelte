<script lang="ts">
  // Admin: accounts found by name or login (searchAccounts, the same public search the site uses,
  // so blocked accounts are not listed: look one up by its exact login to see or lift a block).
  // Each row opens the account's admin page.
  import { gql } from '$lib/api';
  import State from '$lib/components/State.svelte';
  import { count, iso } from '$lib/format';
  import { SEARCH_ACCOUNTS } from '$lib/queries';
  import LoadGate from '$lib/tool/LoadGate.svelte';
  import { loader } from '$lib/tool/loader.svelte';
  import AccountList from './AccountList.svelte';

  const SHOWN = 50;
  /** With `onpick` the rows pick the account instead of opening it, and the list is compact (a filter's lookup). */
  type Account = { id: string; displayName: string; avatar?: string | null };
  let { query, onpick, ontotal, ticked, ontick }: {
    query: string;
    onpick?: (account: { id: string; displayName: string }) => void;
    ontotal?: (n: number | null) => void;
    ticked?: ReadonlySet<string>;
    /** With it the rows have a tick; `shown` is the list in order, for Shift ranges. */
    ontick?: (account: Account, range: boolean, shown: Account[]) => void;
  } = $props();

  const L = loader(async ({ fetch }) => {
    const text = query.trim();
    const r = await gql(SEARCH_ACCOUNTS, { query: text, page: 1, perPage: SHOWN }, fetch);
    ontotal?.(r.searchAccounts.total || null);
    return { text, ...r.searchAccounts };
  });
  $effect(() => () => ontotal?.(null));
</script>

<LoadGate source={L} label="Searching…">
  {#snippet children(r)}
    {#if r.items.length === 0}
      <State title={`No accounts match “${iso(r.text)}”.`}>Search lists only accounts that have signed in, and not blocked ones. Look up a blocked account by its exact login.</State>
    {:else}
      {#if r.total > r.items.length}
        <p class="ui-hint total adm-num" aria-live="polite">Showing {count(r.items.length)} of {count(r.total)}. Narrow your search to see the rest.</p>
      {/if}
      <AccountList items={r.items} {onpick} compact={!!onpick} {ticked} ontick={ontick && ((a, range) => ontick(a, range, r.items.map((i) => i.account)))} />
    {/if}
  {/snippet}
</LoadGate>

<style>
  .total { margin: 0 0 8px; }
</style>
