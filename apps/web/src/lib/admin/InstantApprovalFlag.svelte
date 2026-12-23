<script lang="ts">
  // The "Instant approval" flag on an account (ADR 0041, amendment 2; uploads.grant_instant,
  // audited, the account is told): while it is on, the account's uploads are approved instantly
  // whatever its points, and its upload standing is paused. Turned off, the standing resumes where
  // it was. Staff who only read karma see the flag without the switch.
  import { gql } from '$lib/api';
  import { ACCOUNT_INSTANT_APPROVAL, SET_INSTANT_APPROVAL } from '$lib/queries';
  import { dateTime } from '$lib/format';
  import { fail, notify } from '$lib/tool/notices.svelte';
  import { can } from '$lib/tool/session.svelte';
  import AccountLink from './AccountLink.svelte';
  import Box from './ui/Box.svelte';

  type Props = { accountId: string; onchange?: () => void };
  let { accountId, onchange }: Props = $props();

  const mayGrant = $derived(can('uploads.grant_instant'));
  let flag = $state<{ enabled: boolean; since?: string | null; by?: string | null } | null>(null);
  let busy = $state(false);
  let problem = $state(false);

  async function load() {
    problem = false;
    try {
      flag = (await gql(ACCOUNT_INSTANT_APPROVAL, { accountId })).accountInstantApproval;
    } catch {
      problem = true;
    }
  }
  $effect(() => {
    void accountId;
    flag = null;
    load();
  });

  async function set(enabled: boolean) {
    busy = true;
    try {
      flag = (await gql(SET_INSTANT_APPROVAL, { accountId, enabled })).setInstantApproval;
      notify(enabled ? 'Instant approval granted. The upload standing is paused.' : 'Instant approval removed. The upload standing counts again.');
      onchange?.();
    } catch (err) {
      fail(err);
      await load();
    } finally {
      busy = false;
    }
  }
</script>

<Box title="Instant approval">
  {#if problem}
    <p class="box-none" role="alert">Couldn’t load this. <button class="ui-btn ghost small" type="button" onclick={load}>Try again</button></p>
  {:else if !flag}
    <p class="box-none">Loading…</p>
  {:else}
    <div class="row">
      <label class="ui-check">
        <input type="checkbox" data-testid="instant-approval-flag" checked={flag.enabled} disabled={busy || !mayGrant} onchange={(e) => set(e.currentTarget.checked)} />
        <span>Approve this account’s uploads instantly</span>
      </label>
      {#if flag.enabled && flag.since}
        <span class="ui-hint">Since {dateTime(flag.since)}{#if flag.by}{' by '}<AccountLink id={flag.by} />{/if}</span>
      {/if}
    </div>
    <p class="ui-hint note">Whatever its points. Its upload standing is paused meanwhile, and resumes where it was when this is turned off. The account is notified.{#if !mayGrant} Needs Grant instant approval to change.{/if}</p>
  {/if}
</Box>

<style>
  .row { display: flex; flex-wrap: wrap; align-items: center; gap: 4px 16px; min-height: 44px; }
  .row .ui-hint { font-size: var(--t-tool); } /* the label's size, so both sit on one baseline */
  .note { margin: 0 0 8px; }
</style>
