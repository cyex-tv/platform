<script lang="ts">
  // Give an account subscription days with no payment and no renewal (subscriptions.grant, ADR 0055):
  // 1 to 3.650 days, added after any time it already has, with a reason for the audit trail.
  // The server's words for a refusal show in the dialog; it stays open to try again.
  import Dialog from '$lib/components/Dialog.svelte';
  import Segmented from '$lib/components/Segmented.svelte';
  import { gql } from '$lib/api';
  import { count } from '$lib/format';
  import { GRANT_SUBSCRIPTION } from '$lib/queries';
  import { notify } from '$lib/tool/notices.svelte';
  import { daysText } from './shop-codes';
  import { GRANT_DAYS_MAX, GRANT_PICKS, GRANT_REASON_MAX, grantDays, grantMessage } from './subscription-grant';

  let { accountId, ongiven }: { accountId: string; ongiven?: () => void } = $props();

  let dialog: Dialog;
  let days = $state('');
  let reason = $state('');
  let busy = $state(false);
  let problem = $state('');
  const n = $derived(grantDays(days));
  const picks = GRANT_PICKS.map((d) => ({ value: String(d), label: String(d) }));

  export function open() {
    days = '';
    reason = '';
    problem = '';
    dialog.open();
  }

  async function submit(e: SubmitEvent) {
    e.preventDefault();
    if (busy || n === null || !reason.trim()) return;
    busy = true;
    problem = '';
    try {
      await gql(GRANT_SUBSCRIPTION, { accountId, days: n, reason: reason.trim() });
      dialog.close();
      notify(`Gave ${daysText(n)} of subscription.`);
      ongiven?.();
    } catch (err) {
      problem = grantMessage(err);
    } finally {
      busy = false;
    }
  }
</script>

<Dialog bind:this={dialog} title="Give subscription" {busy} guard={!!(days.trim() || reason.trim())} onsubmit={submit}>
  <div>
    <div class="adm-lv">
      <span class="l" id="gs-days">Days<small>1 to {count(GRANT_DAYS_MAX)}</small></span>
      <span class="v">
        <input class="ui-input adm-num" inputmode="numeric" bind:value={days} aria-labelledby="gs-days" aria-invalid={days.trim() && n === null ? 'true' : undefined} />
        <Segmented label="Days" size="s" options={picks} value={days.trim()} onchange={(v) => (days = v)} />
        {#if days.trim() && n === null}<span class="ui-error" role="alert">Enter 1 to 3.650 days.</span>{/if}
      </span>
    </div>
    <label class="adm-lv top">
      <span class="l">Reason<small>Staff only, kept in the audit log</small></span>
      <span class="v"><textarea class="ui-input" rows="3" maxlength={GRANT_REASON_MAX} bind:value={reason}></textarea></span>
    </label>
  </div>
  <p class="ui-hint">Added after any time they already have. No payment, no renewal.</p>
  {#if problem}<p class="ui-error" role="alert">{problem}</p>{/if}
  {#snippet footer()}
    <button class="ui-btn secondary" type="button" onclick={() => dialog.close()}>Cancel</button>
    <button class="ui-btn primary" type="submit" disabled={busy || n === null || !reason.trim()}>{busy ? 'Giving…' : 'Give'}</button>
  {/snippet}
</Dialog>

<style>
  .adm-lv.top { align-items: start; }
  textarea { resize: vertical; min-height: 72px; flex: 1 1 180px; min-width: 0; }
</style>
