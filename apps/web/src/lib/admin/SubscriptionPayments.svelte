<script lang="ts">
  // The renewing subscription's payments (Polar) on the staff account page: when, what kind, the
  // amount and where each stands. With subscriptions.refund a paid one has Refund: Polar is asked
  // for a full refund and the row reads "Refund requested" until Polar's webhook confirms it, which
  // ends the subscription at once. Staff who only read billing see the list without the control.
  import { ApiError, gql } from '$lib/api';
  import type { AccountSubscriptionPaymentsQuery } from '$lib/gql/graphql';
  import { ACCOUNT_SUBSCRIPTION_PAYMENTS, REFUND_SUBSCRIPTION_PAYMENT } from '$lib/queries';
  import { dateTime } from '$lib/format';
  import { price } from '$lib/shop/shop';
  import { can } from '$lib/tool/session.svelte';
  import ReasonDialog from '$lib/tool/ReasonDialog.svelte';
  import { notify } from '$lib/tool/notices.svelte';
  import { PAYMENT_STATUS, paymentKind, subscriptionRefundMessage } from './subscription-payments';

  type Payment = AccountSubscriptionPaymentsQuery['accountSubscriptionPayments'][number];
  let { accountId }: { accountId: string } = $props();

  let rows = $state<Payment[] | null>(null);
  let problem = $state(false);
  let target = $state<Payment | null>(null);
  let refund: ReasonDialog;
  let seq = 0;
  const canRefund = $derived(can('subscriptions.refund'));

  async function load() {
    const mine = ++seq;
    problem = false;
    try {
      const r = await gql(ACCOUNT_SUBSCRIPTION_PAYMENTS, { accountId });
      if (mine === seq) rows = r.accountSubscriptionPayments;
    } catch {
      if (mine === seq) problem = true;
    }
  }
  $effect(() => {
    void accountId;
    rows = null;
    load();
  });

  async function doRefund(reason: string) {
    if (!target) return;
    const row = target;
    try {
      const r = await gql(REFUND_SUBSCRIPTION_PAYMENT, { polarOrderId: row.polarOrderId, reason });
      const now = r.refundSubscriptionPayment;
      rows = rows?.map((p) => (p.polarOrderId === now.polarOrderId ? now : p)) ?? null;
      notify('Refund requested. The subscription ends when Polar confirms it.');
    } catch (e) {
      // The dialog says why. When the payment changed under us, or Polar didn't answer (it stays
      // "Refund requested"), show its real state.
      if (e instanceof ApiError && ['already_refunded', 'refund_in_progress', 'refund_failed'].includes(e.code)) void load();
      throw e;
    }
  }
</script>

<h3 class="box-sub">Subscription payments</h3>
{#if problem}
  <p class="box-none">Couldn’t load the payments. <button class="link" type="button" onclick={load}>Try again</button></p>
{:else if !rows}
  <p class="box-none">Loading payments…</p>
{:else if rows.length === 0}
  <p class="box-none">No subscription payments.</p>
{:else}
  <table class="adm-table stack" data-testid="subscription-payments">
    <thead><tr><th>Paid</th><th>Kind</th><th class="num">Amount</th><th>Status</th>{#if canRefund}<th><span class="sr">Actions</span></th>{/if}</tr></thead>
    <tbody>
      {#each rows as p (p.polarOrderId)}
        <tr>
          <td class="pk mono">{dateTime(p.paidAt)}</td>
          <td data-l="Kind">{paymentKind(p)}</td>
          <td data-l="Amount" class="num">{price(p.amountCents, p.currency)}</td>
          <td data-l="Status"><span class="adm-flags"><span class:warn={p.status !== 'PAID'}>{PAYMENT_STATUS[p.status]}</span></span></td>
          {#if canRefund}
            <td data-l="Actions" class="act">
              {#if p.status === 'PAID'}
                <button class="ui-btn danger small" type="button" onclick={() => { target = p; refund.open(); }}>Refund</button>
              {/if}
            </td>
          {/if}
        </tr>
      {/each}
    </tbody>
  </table>
  {#if canRefund}
    <p class="ui-hint">Refunds the full payment through Polar. The subscription ends at once when Polar confirms it, and it doesn’t renew.</p>
  {/if}
{/if}

<ReasonDialog
  bind:this={refund}
  title={target ? `Refund ${price(target.amountCents, target.currency)} from ${dateTime(target.paidAt)}` : 'Refund payment'}
  hint="Staff only. Hidden from the subscriber. 1 to 500 characters."
  action="Refund"
  danger
  max={500}
  describe={subscriptionRefundMessage}
  onsubmit={doRefund}
/>

<style>
  .act { text-align: right; }
  .link { padding: 0; border: 0; background: none; font: inherit; font-weight: 600; color: var(--accent-text); cursor: pointer; }
  .link:focus-visible { outline: 2px solid var(--focus-ring); outline-offset: 2px; border-radius: var(--radius-sm); }
  .sr { position: absolute; width: 1px; height: 1px; overflow: hidden; clip-path: inset(50%); white-space: nowrap; }
  .ui-hint { margin: 8px 0 0; }
</style>
