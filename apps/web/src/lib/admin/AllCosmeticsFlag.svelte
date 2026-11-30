<script lang="ts">
  // The "All cosmetics" flag on an account (changed with cosmetics.grant_all, audited; read-only
  // for staff who only read ownership: cosmetics.grant, entitlements.view): while it is on the account
  // is entitled to every badge and paint, including ones made later. It is one more source that
  // is worked out when ownership is asked, so turning it off leaves anything the account holds
  // another way (a grant, a purchase, a code, an event) and unequips what it only had through the flag.
  import { gql } from '$lib/api';
  import { ACCOUNT_ALL_COSMETICS, SET_ALL_COSMETICS } from '$lib/queries';
  import { dateTime } from '$lib/format';
  import { fail, notify } from '$lib/tool/notices.svelte';
  import AccountLink from './AccountLink.svelte';
  import Box from './ui/Box.svelte';

  type Props = { accountId: string; canChange?: boolean; onchange?: () => void };
  let { accountId, canChange = true, onchange }: Props = $props();

  let flag = $state<{ enabled: boolean; since?: string | null; by?: string | null } | null>(null);
  let busy = $state(false);
  let problem = $state(false);

  async function load() {
    problem = false;
    try {
      flag = (await gql(ACCOUNT_ALL_COSMETICS, { accountId })).accountAllCosmetics;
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
      flag = (await gql(SET_ALL_COSMETICS, { accountId, enabled })).setAllCosmetics;
      notify(enabled ? 'All cosmetics turned on.' : 'All cosmetics turned off.');
      onchange?.();
    } catch (err) {
      fail(err);
      await load();
    } finally {
      busy = false;
    }
  }
</script>

<Box title="All cosmetics">
  {#if problem}
    <p class="box-none" role="alert">Couldn’t load this. <button class="ui-btn ghost small" type="button" onclick={load}>Try again</button></p>
  {:else if !flag}
    <p class="box-none">Loading…</p>
  {:else}
    <div class="row">
      <label class="ui-check">
        <input type="checkbox" checked={flag.enabled} disabled={busy || !canChange} onchange={(e) => set(e.currentTarget.checked)} />
        <span>Entitled to every badge and paint</span>
      </label>
      {#if flag.enabled && flag.since}
        <span class="ui-hint">Since {dateTime(flag.since)}{#if flag.by}{' by '}<AccountLink id={flag.by} />{/if}</span>
      {/if}
    </div>
    <p class="ui-hint note">Includes ones uploaded later. Turning it off keeps whatever the account holds another way: grants, purchases, codes and roles.</p>
  {/if}
</Box>

<style>
  .row { display: flex; flex-wrap: wrap; align-items: center; gap: 4px 16px; min-height: 44px; }
  .note { margin: 0 0 8px; }
</style>
