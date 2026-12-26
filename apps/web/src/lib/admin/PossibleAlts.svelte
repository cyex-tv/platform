<script lang="ts">
  // Accounts that look like the same person's (linkedAccounts, users.linked_accounts, ADR 0097),
  // the surest first: a shared browser, a login that moved, or a shared IP address, and when they
  // last shared it. A hint for a person to judge; nothing acts on it.
  import { gql } from '$lib/api';
  import type { LinkedAccountsQuery } from '$lib/gql/graphql';
  import { LINKED_ACCOUNTS } from '$lib/queries';
  import { count, date } from '$lib/format';
  import AccountLink from './AccountLink.svelte';
  import { CONFIDENCE, reasonText } from './ip-restrictions';
  import Box from './ui/Box.svelte';
  import More from './ui/More.svelte';
  import PanelState from './ui/PanelState.svelte';

  type Row = LinkedAccountsQuery['linkedAccounts'][number];
  let { accountId }: { accountId: string } = $props();
  let rows = $state<Row[] | null>(null);
  let problem = $state(false);
  const LIMIT = 8;
  let all = $state(false);
  let seq = 0;

  async function load() {
    const mine = ++seq;
    problem = false;
    try {
      const r = (await gql(LINKED_ACCOUNTS, { accountId })).linkedAccounts;
      if (mine === seq) rows = r;
    } catch {
      if (mine === seq) problem = true;
    }
  }
  $effect(() => {
    void accountId;
    rows = null;
    all = false;
    load();
  });
  const last = (r: Row) => r.reasons.reduce((t, x) => (x.lastSeenAt > t ? x.lastSeenAt : t), '');
</script>

<Box title="Possible alt accounts" count={rows ? count(rows.length) : null}>
  {#if problem || !rows}
    <PanelState {problem} what="possible alt accounts" onretry={load} />
  {:else if rows.length === 0}
    <p class="box-none">No other account shares a browser, login or IP address with this one in the last 90 days.</p>
  {:else}
    <table class="adm-table stack">
      <thead><tr><th>Account</th><th>Match</th><th>Shared</th><th>Joined</th><th>Last shared</th></tr></thead>
      <tbody>
        {#each all ? rows : rows.slice(0, LIMIT) as r (r.account.id)}
          <tr>
            <td class="pk lead">
              <AccountLink id={r.account.id} name={r.account.displayName} />
              {#if r.blocked || r.uploadsBlocked || r.deleted}
                <span class="adm-flags">{#if r.deleted}<span>Deleted</span>{/if}{#if r.blocked}<span class="warn">Blocked</span>{:else if r.uploadsBlocked}<span class="warn">Uploads restricted</span>{/if}</span>
              {/if}
            </td>
            <td data-l="Match" class:sure={r.confidence === 'STRONG'}>{CONFIDENCE[r.confidence]}</td>
            <td data-l="Shared"><ul>{#each r.reasons as x, i (i)}<li>{reasonText(x)}</li>{/each}</ul></td>
            <td data-l="Joined" class="mono">{date(r.createdAt)}</td>
            <td data-l="Last shared" class="mono">{date(last(r))}</td>
          </tr>
        {/each}
      </tbody>
    </table>
    <More total={rows.length} limit={LIMIT} bind:expanded={all} />
    <p class="box-none">Families, schools and mobile networks share an IP address, so “Possible” alone proves nothing.</p>
  {/if}
</Box>

<style>
  .adm-table { border-top: 0; }
  .lead { font-size: var(--t-small); font-weight: 600; }
  ul { list-style: none; margin: 0; padding: 0; }
  li { overflow-wrap: anywhere; }
  .sure { font-weight: 600; color: var(--text); }
</style>
