<script lang="ts">
  // Your renewing subscription, in Settings → Billing: the plan, where it stands, when it renews or
  // ends, and what you can do (subscribe, cancel, resume, open Polar's portal for payment method and
  // invoices). Nothing is paid or granted here: the panel opens Polar's checkout and then asks the
  // API until its webhook has made the subscription ACTIVE. Hidden while subscribing isn't set up and
  // there is nothing to show.
  import Section from '$lib/components/Section.svelte';
  import FactRows from '$lib/components/FactRows.svelte';
  import { gql } from '$lib/api';
  import { progressLine } from '$lib/admin/subscriber-rewards';
  import { date } from '$lib/format';
  import { MY_SUBSCRIBER_PROGRESS } from '$lib/queries';
  import { chargeNote, nextCharge } from '$lib/subscription/hub';
  import Confirm from '$lib/tool/Confirm.svelte';
  import { cancel, loadBilling, openPortal, resume, resetSubscription, subscribe, subscription as sub } from './subscription.svelte';

  $effect(() => {
    void loadBilling();
    // Back from the provider's page: the payment may be confirmed by now.
    return resetSubscription;
  });

  // Months so far and the next reward (ADR 0050); nothing while no step is launched or it can't be read.
  let progress = $state<string | null>(null);
  $effect(() => {
    void gql(MY_SUBSCRIBER_PROGRESS, {}).then((r) => (progress = progressLine(r.mySubscriberProgress))).catch(() => (progress = null));
  });

  const b = $derived(sub.billing);
  const ends = $derived(b?.paidUntil ? date(b.paidUntil) : null);
  const waiting = $derived(sub.phase === 'confirming' || sub.phase === 'slow');
  const STATE: Record<string, string> = { NONE: 'Not subscribed', ACTIVE: 'Active', CANCELING: 'Cancelled', PAST_DUE: 'Payment failed', ENDED: 'Ended' };
  const facts = $derived.by(() => {
    if (!b) return [];
    const rows: { label: string; value: string; mono?: boolean; tone?: 'ok' | 'warn' | 'bad' | 'muted' }[] = [
      { label: 'Plan', value: 'Subscriber' },
      { label: 'Status', value: STATE[b.state] ?? b.state, tone: b.state === 'ACTIVE' ? 'ok' : b.state === 'PAST_DUE' ? 'bad' : b.state === 'CANCELING' ? 'warn' : 'muted' },
    ];
    if (b.state === 'ACTIVE' && b.renewsAt) rows.push({ label: b.trial || b.moved ? 'First charge' : 'Next charge', value: nextCharge(b), mono: true });
    else if (b.state === 'CANCELING' && ends) rows.push({ label: 'Runs out', value: ends, mono: true });
    else if (b.state === 'PAST_DUE' && ends) rows.push({ label: 'Paid until', value: ends, mono: true });
    else if (ends) rows.push({ label: 'Runs out', value: ends, mono: true });
    return rows;
  });
  const moved = $derived(b ? chargeNote(b) : null);
  const live = $derived(b?.state === 'ACTIVE' || b?.state === 'CANCELING' || b?.state === 'PAST_DUE');
</script>

{#if b && (b.available || b.state !== 'NONE' || ends)}
  <Section title="Subscription" id="subscription-h">
    {#if waiting}
      <p class="note" role="status">{sub.phase === 'slow' ? 'Still waiting for the payment to be confirmed. This can take a minute; it keeps checking.' : 'Confirming your payment…'}</p>
    {:else if b.state === 'NONE' || b.state === 'ENDED'}
      <p class="note">
        {#if ends}You’re subscribed until <time class="ui-mono">{ends}</time>.{:else}A monthly subscription that renews until you cancel it. Our <a href="/terms#shop" target="_blank" rel="noopener">terms</a> apply.{/if}
      </p>
    {/if}
    {#if facts.length && !(b.state === 'NONE' && !ends)}<FactRows items={facts} label="Subscription" />{/if}
    {#if progress}<p class="note progress">{progress}</p>{/if}
    {#if b.state === 'CANCELING'}
      <p class="note">It won’t renew. You keep your subscription until {ends ?? 'the end of the paid time'}, and nothing is charged again. Resume to keep it going.</p>
    {:else if b.state === 'PAST_DUE'}
      <p class="note">The last payment didn’t go through. Update your payment method in the portal; it’s tried again automatically.</p>
    {:else if moved}
      <p class="note">{moved}</p>
    {/if}
    {#if sub.error}<p class="err" role="alert">{sub.error}</p>{/if}
    <div class="acts">
      {#if (b.state === 'NONE' || b.state === 'ENDED') && b.available}
        <button class="ui-btn primary" type="button" disabled={sub.phase !== 'idle'} onclick={() => subscribe()}>{sub.phase === 'starting' ? 'Opening…' : 'Subscribe'}</button>
      {/if}
      {#if b.state === 'CANCELING'}
        <button class="ui-btn primary" type="button" disabled={sub.busy} onclick={resume}>{sub.busy ? 'Resuming…' : 'Resume subscription'}</button>
      {/if}
      {#if b.state === 'ACTIVE' || b.state === 'PAST_DUE'}
        <Confirm label="Cancel subscription" confirm="Click again to cancel" busy={sub.busy} onconfirm={cancel} />
      {/if}
      {#if live || b.canManage}
        <button class="ui-btn secondary" type="button" disabled={sub.busy} onclick={openPortal}>Manage payment and invoices</button>
      {/if}
    </div>
  </Section>
{/if}

<style>
  .note { margin: 0 0 12px; font-size: var(--t-small); color: var(--muted); }
  .note a { color: var(--text); text-decoration: underline; text-decoration-color: var(--border-strong); text-underline-offset: 2px; }
  .err { margin: 12px 0 0; font-size: var(--t-small); color: var(--danger); }
  .acts { display: flex; flex-wrap: wrap; gap: 8px; margin-top: 12px; }
</style>
