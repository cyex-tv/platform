<script lang="ts">
  // Restricts one IP address (placeIpRestriction, users.restrict_ips, ADR 0097): what it stops, how
  // long and why. `open(address)` from an account's address, `open()` to type one.
  import DateInput from '$lib/components/DateInput.svelte';
  import Dialog from '$lib/components/Dialog.svelte';
  import Segmented from '$lib/components/Segmented.svelte';
  import { gql } from '$lib/api';
  import { PLACE_IP_RESTRICTION } from '$lib/queries';
  import type { IpRestrictionKind } from '$lib/gql/graphql';
  import { count, dateTime, toLocalInput } from '$lib/format';
  import { fail, notify } from '$lib/tool/notices.svelte';
  import { IP_KINDS, ipKindLabel, type IpKind } from './ip-restrictions';
  import { DURATIONS, endFor, type Duration } from './restrictions';

  let { onplaced }: { onplaced: () => void } = $props();
  const uid = $props.id();
  let dialog: Dialog;
  let given = $state('');
  let address = $state('');
  let accounts = $state(0);
  let kind = $state<IpKind>('NEW_ACCOUNTS');
  let length = $state<Duration>('7d');
  let custom = $state('');
  let minLocal = $state('');
  let reason = $state('');
  let error = $state('');
  let busy = $state(false);

  export function open(of = '', used = 0) {
    given = address = of;
    accounts = used;
    kind = 'NEW_ACCOUNTS';
    length = '7d';
    const now = Date.now();
    minLocal = toLocalInput(new Date(now + 60_000));
    custom = toLocalInput(new Date(now + 14 * 24 * 3_600_000));
    reason = '';
    error = '';
    dialog.open();
  }

  async function place(e: SubmitEvent) {
    e.preventDefault();
    if (busy) return;
    error = '';
    if (!address.trim()) return void (error = 'Enter an IP address.');
    if (!reason.trim()) return void (error = 'Enter a reason. Visible to staff only.');
    let until: string | null;
    try {
      until = endFor(length, new Date(), custom);
    } catch (err) {
      error = (err as Error).message;
      return;
    }
    busy = true;
    try {
      const r = (await gql(PLACE_IP_RESTRICTION, { input: { address: address.trim(), kind: kind as IpRestrictionKind, until, reason: reason.trim() } })).placeIpRestriction;
      notify(`${ipKindLabel(r.kind)} restricted for ${r.address} ${until ? `until ${dateTime(until)}` : 'permanently'}.`);
      dialog.close();
      onplaced();
    } catch (err) {
      fail(err);
    } finally {
      busy = false;
    }
  }
</script>

<Dialog bind:this={dialog} class="restrict-ip" titleId="{uid}-t" {busy} guard={!!reason.trim()} onsubmit={place}>
  {#snippet heading()}Restrict IP address{/snippet}
  {#if given}
    <p class="who"><span class="ui-mono">{given}</span>{#if accounts > 1}<span class="ui-hint">Used by {count(accounts)} accounts. The restriction applies to all of them.</span>{/if}</p>
  {:else}
    <label class="ui-field">
      <span class="ui-label">IP address</span>
      <input class="ui-input" type="text" maxlength="64" autocomplete="off" autocapitalize="none" spellcheck="false" placeholder="203.0.113.7" bind:value={address} />
    </label>
  {/if}
  <div class="ui-field">
    <span class="ui-label" aria-hidden="true">Stops</span>
    <div class="len"><Segmented label="Stops" size="s" options={IP_KINDS} value={kind} onchange={(v) => (kind = v)} /></div>
    <span class="ui-hint kh">{IP_KINDS.find((k) => k.value === kind)?.hint}</span>
  </div>
  <div class="ui-field">
    <span class="ui-label" aria-hidden="true">Duration</span>
    <div class="len wide-only"><Segmented label="Duration" size="s" options={DURATIONS} value={length} onchange={(v) => (length = v)} /></div>
    <select class="ui-input narrow-only" aria-label="Duration" bind:value={length}>
      {#each DURATIONS as d (d.value)}<option value={d.value}>{d.label}</option>{/each}
    </select>
    {#if length === 'custom'}
      <div class="ui-field until">
        <label class="ui-label" for="{uid}-ends">Ends</label>
        <DateInput id="{uid}-ends" class="ui-input" type="datetime-local" bind:value={custom} min={minLocal} />
      </div>
    {/if}
  </div>
  <label class="ui-field">
    <span class="ui-label">Reason</span>
    <textarea class="ui-input" rows="3" maxlength="500" bind:value={reason} aria-describedby="{uid}-r"></textarea>
    <span class="ui-hint" id="{uid}-r">Visible to staff only.</span>
  </label>
  {#if error}<p class="ui-error" role="alert">{error}</p>{/if}
  {#snippet footer()}
    <button class="ui-btn secondary" type="button" onclick={() => dialog.close()}>Cancel</button>
    <button class="ui-btn {kind === 'SIGN_IN' ? 'danger' : 'primary'}" type="submit" disabled={busy}>Restrict</button>
  {/snippet}
</Dialog>

<style>
  :global(.ui-dialog.restrict-ip) { width: min(600px, calc(100vw - 24px)); }
  .who { display: grid; gap: 2px; margin: 0 0 12px; overflow-wrap: anywhere; }
  /* Two lines (three on a phone), so picking another kind never moves what is below. */
  .kh { display: block; min-height: 3em; }
  .narrow-only { display: none; }
  @media (max-width: 639.98px) { .kh { min-height: 4.5em; } .wide-only { display: none; } .narrow-only { display: block; } }
  .until { margin-top: 8px; }
  textarea { resize: vertical; min-height: 72px; width: 100%; }
  .len :global(.seg) { flex-wrap: wrap; overflow: visible; }
</style>
