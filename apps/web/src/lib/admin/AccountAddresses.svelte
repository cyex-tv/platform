<script lang="ts">
  // The IP addresses an account was used from (accountAddresses, ADR 0097), what is restricted on
  // each, and Restrict for staff with users.restrict_ips. `refresh` reads it again; `onrestrict`
  // opens the page's dialog.
  import { gql } from '$lib/api';
  import type { AccountAddressesQuery } from '$lib/gql/graphql';
  import { ACCOUNT_ADDRESSES } from '$lib/queries';
  import { count, dateTime } from '$lib/format';
  import { ipKindLabel } from './ip-restrictions';
  import Box from './ui/Box.svelte';
  import More from './ui/More.svelte';
  import PanelState from './ui/PanelState.svelte';

  type Row = AccountAddressesQuery['accountAddresses'][number];
  let { accountId, refresh = 0, onrestrict }: { accountId: string; refresh?: number; onrestrict?: (address: string, accounts: number) => void } = $props();
  let rows = $state<Row[] | null>(null);
  let problem = $state(false);
  const LIMIT = 6;
  let all = $state(false);
  let seq = 0;

  async function load() {
    const mine = ++seq;
    problem = false;
    try {
      const r = (await gql(ACCOUNT_ADDRESSES, { accountId })).accountAddresses;
      if (mine === seq) rows = r;
    } catch {
      if (mine === seq) problem = true;
    }
  }
  $effect(() => {
    void accountId;
    rows = null;
    all = false;
  });
  $effect(() => {
    void accountId;
    void refresh;
    load();
  });
</script>

<Box title="IP addresses" count={rows ? count(rows.length) : null}>
  {#if problem || !rows}
    <PanelState {problem} what="IP addresses" onretry={load} />
  {:else if rows.length === 0}
    <p class="box-none">Not used on the website in the last 90 days.</p>
  {:else}
    <table class="adm-table stack">
      <thead><tr><th>Address</th><th>Accounts</th><th>First seen</th><th>Last seen</th><th>Restricted</th>{#if onrestrict}<th><span class="sr-only">Actions</span></th>{/if}</tr></thead>
      <tbody>
        {#each all ? rows : rows.slice(0, LIMIT) as r (r.address)}
          <tr>
            <td class="pk lead mono" title={r.address}>{r.address}</td>
            <td data-l="Accounts" class="mono">{count(r.accounts)}</td>
            <td data-l="First seen" class="mono">{dateTime(r.firstSeenAt)}</td>
            <td data-l="Last seen" class="mono">{dateTime(r.lastSeenAt)}</td>
            <td data-l="Restricted">{#if r.restrictions.length}<span class="adm-flags"><span class="warn">{r.restrictions.map((x) => ipKindLabel(x.kind)).join(', ')}</span></span>{:else}No{/if}</td>
            {#if onrestrict}<td class="act"><button class="ui-btn ghost small" type="button" aria-label="Restrict {r.address}" onclick={() => onrestrict(r.address, r.accounts)}>Restrict</button></td>{/if}
          </tr>
        {/each}
      </tbody>
    </table>
    <More total={rows.length} limit={LIMIT} bind:expanded={all} />
  {/if}
</Box>

<style>
  .adm-table { border-top: 0; }
  .act { text-align: right; width: 1%; white-space: nowrap; }
</style>
