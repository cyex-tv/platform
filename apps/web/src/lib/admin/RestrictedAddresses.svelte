<script lang="ts">
  // Every running IP restriction, whoever used the address (ipRestrictions, users.restrict_ips, ADR
  // 0097), so a permanent one can still be lifted once no account lists the address. Lift, and
  // "Restrict an IP" for one that is typed.
  import { gql } from '$lib/api';
  import type { IpRestrictionsQuery } from '$lib/gql/graphql';
  import { IP_RESTRICTIONS, LIFT_IP_RESTRICTION } from '$lib/queries';
  import { count, dateTime } from '$lib/format';
  import Confirm from '$lib/tool/Confirm.svelte';
  import { fail, notify } from '$lib/tool/notices.svelte';
  import AccountLink from './AccountLink.svelte';
  import { ipKindLabel } from './ip-restrictions';
  import Box from './ui/Box.svelte';
  import More from './ui/More.svelte';
  import PanelState from './ui/PanelState.svelte';

  type Row = IpRestrictionsQuery['ipRestrictions'][number];
  let { refresh = 0, onrestrict, onlifted }: { refresh?: number; onrestrict: () => void; onlifted: () => void } = $props();
  let rows = $state<Row[] | null>(null);
  let problem = $state(false);
  let busy = $state<string | null>(null);
  const LIMIT = 5;
  let all = $state(false);
  let seq = 0;

  async function load() {
    const mine = ++seq;
    problem = false;
    try {
      const r = (await gql(IP_RESTRICTIONS, {})).ipRestrictions;
      if (mine === seq) rows = r;
    } catch {
      if (mine === seq) problem = true;
    }
  }
  $effect(() => {
    void refresh;
    load();
  });

  async function lift(r: Row) {
    if (busy) return;
    busy = r.id;
    try {
      await gql(LIFT_IP_RESTRICTION, { id: r.id });
      notify(`Restriction lifted: ${ipKindLabel(r.kind)} for ${r.address}.`);
    } catch (err) {
      fail(err);
    } finally {
      busy = null;
      onlifted();
    }
  }
</script>

<Box title="All restricted IP addresses" count={rows ? count(rows.length) : null}>
  {#snippet actions()}<button class="ui-btn ghost small" type="button" onclick={onrestrict}>Restrict an IP</button>{/snippet}
  {#if problem || !rows}
    <PanelState {problem} what="restricted IP addresses" onretry={load} />
  {:else if rows.length === 0}
    <p class="box-none">No IP address is restricted.</p>
  {:else}
    <table class="adm-table stack">
      <thead><tr><th>Address</th><th>Stops</th><th>Ends</th><th>Reason</th><th>By</th><th><span class="sr-only">Actions</span></th></tr></thead>
      <tbody>
        {#each all ? rows : rows.slice(0, LIMIT) as r (r.id)}
          <tr>
            <td class="pk lead mono" title={r.address}>{r.address}</td>
            <td data-l="Stops">{ipKindLabel(r.kind)}</td>
            <td data-l="Ends" class="mono">{r.endsAt ? dateTime(r.endsAt) : 'Permanent'}</td>
            <td data-l="Reason" class="why">{r.reason}</td>
            <td data-l="By">{#if r.createdBy}<AccountLink id={r.createdBy} />{:else}Unknown{/if}</td>
            <td class="act"><Confirm small tone="plain" label="Lift" name="{ipKindLabel(r.kind)} for {r.address}" confirm="Click again to lift" busy={busy === r.id} onconfirm={() => lift(r)} /></td>
          </tr>
        {/each}
      </tbody>
    </table>
    <More total={rows.length} limit={LIMIT} bind:expanded={all} />
  {/if}
</Box>

<style>
  .adm-table { border-top: 0; }
  .why { overflow-wrap: anywhere; }
  .act { text-align: right; width: 1%; white-space: nowrap; }
</style>
