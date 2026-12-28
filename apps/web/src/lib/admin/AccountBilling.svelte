<script lang="ts">
  // Billing on the staff account page: the account's latest orders (bought or received, from the
  // shop), its subscription periods, past, current and to come, and the renewing subscription's
  // payments and gifts (refundable with subscriptions.refund; SubscriptionPayments, SubscriptionGifts).
  // With subscriptions.grant, "Give subscription" adds days with no payment (GiveSubscription).
  import PanelState from './ui/PanelState.svelte';
  import { gql } from '$lib/api';
  import type { AccountSubscriptionBillingQuery, AccountSubscriptionsQuery, AdminOrdersQuery } from '$lib/gql/graphql';
  import { ACCOUNT_SUBSCRIPTION_BILLING, ACCOUNT_SUBSCRIPTIONS, ADMIN_ORDERS } from '$lib/queries';
  import Icon from '$lib/components/Icon.svelte';
  import { count, date, dateTime, iso } from '$lib/format';
  import Box from './ui/Box.svelte';
  import GiveSubscription from './GiveSubscription.svelte';
  import { can } from '$lib/tool/session.svelte';
  import SubscriptionPayments from './SubscriptionPayments.svelte';
  import SubscriptionGifts from './SubscriptionGifts.svelte';
  import { orderRow, orderStatusText, price } from '$lib/shop/shop';

  type Orders = AdminOrdersQuery['orders'];
  type Sub = AccountSubscriptionsQuery['accountSubscriptions'][number];
  let { accountId }: { accountId: string } = $props();
  const PER = 8;

  let orders = $state<Orders | null>(null);
  let subs = $state<Sub[] | null>(null);
  let renewal = $state<AccountSubscriptionBillingQuery['accountSubscriptionBilling'] | null>(null);
  let problem = $state(false);
  let seq = 0;
  let give: GiveSubscription;
  const canGive = $derived(can('subscriptions.grant'));

  async function load() {
    const mine = ++seq;
    problem = false;
    try {
      const [o, s, r] = await Promise.all([
        gql(ADMIN_ORDERS, { accountId, page: 1, perPage: PER }),
        gql(ACCOUNT_SUBSCRIPTIONS, { accountId }),
        gql(ACCOUNT_SUBSCRIPTION_BILLING, { accountId }),
      ]);
      if (mine !== seq) return;
      orders = o.orders;
      subs = s.accountSubscriptions;
      renewal = r.accountSubscriptionBilling;
    } catch {
      if (mine === seq) problem = true;
    }
  }
  // After a grant: the periods and the renewing subscription, without the panel's loading state.
  async function refreshSubs() {
    try {
      const [s, r] = await Promise.all([gql(ACCOUNT_SUBSCRIPTIONS, { accountId }), gql(ACCOUNT_SUBSCRIPTION_BILLING, { accountId })]);
      subs = s.accountSubscriptions;
      renewal = r.accountSubscriptionBilling;
    } catch {
      void load();
    }
  }
  $effect(() => {
    void accountId;
    orders = null;
    subs = null;
    renewal = null;
    load();
  });

  const STATE: Record<string, string> = { PAST: 'Ended', CURRENT: 'Active', FUTURE: 'Scheduled' };
  // The renewing subscription (at the payment provider), read-only: whether and when it renews.
  const RENEWAL: Record<string, string> = { ACTIVE: 'Renews', CANCELING: 'Cancelled, ends', PAST_DUE: 'Payment failed', ENDED: 'Ended' };
  const spent = $derived(
    (orders?.items ?? []).filter((o) => o.status === 'PAID' && o.buyer?.id === accountId).reduce((n, o) => n + (o.paidTotalCents ?? o.amountCents), 0),
  );
  const currency = $derived(orders?.items.find((o) => o.status === 'PAID')?.paidCurrency ?? orders?.items[0]?.currency ?? 'EUR');
</script>

<Box title="Subscriptions and orders">
  {#snippet actions()}
    {#if canGive}<button class="ui-btn secondary small" type="button" onclick={() => give.open()}>Give subscription</button>{/if}
    <a class="ui-btn ghost small" href="/admin/shop/orders?account={encodeURIComponent(accountId)}">All orders<Icon name="arrow-right" size={14} /></a>
  {/snippet}
  {#if problem || (!orders || !subs)}
    <PanelState problem={problem} what="billing" onretry={load} />
  {:else}
    <h3 class="box-sub">Subscriptions</h3>
    {#if renewal && renewal.state !== 'NONE'}
      <p class="renewal" data-testid="renewal">
        Renewing subscription: {RENEWAL[renewal.state] ?? renewal.state}{#if renewal.state === 'ACTIVE' && renewal.renewsAt}{' '}<span class="mono">{date(renewal.renewsAt)}</span>{:else if renewal.state === 'CANCELING' && renewal.paidUntil}{' '}<span class="mono">{date(renewal.paidUntil)}</span>{/if}
      </p>
    {/if}
    {#if subs.length === 0}
      <p class="box-none">No subscription periods.</p>
    {:else}
      <table class="adm-table stack">
        <thead><tr><th>Plan</th><th>From</th><th>To</th><th>Source</th><th>Status</th></tr></thead>
        <tbody>
          {#each subs as s (s.id)}
            <tr>
              <td class="pk"><strong>{s.plan}</strong></td>
              <td data-l="From" class="mono">{date(s.startsAt)}</td>
              <td data-l="To" class="mono">{s.endsAt ? date(s.endsAt) : 'Renews'}</td>
              <td data-l="Source">{s.source}</td>
              <td data-l="State"><span class="adm-flags"><span class:ok={s.state === 'CURRENT'}>{STATE[s.state]}</span></span></td>
            </tr>
          {/each}
        </tbody>
      </table>
    {/if}
    <SubscriptionPayments {accountId} />
    <SubscriptionGifts {accountId} />
    <h3 class="box-sub">
      Orders
      {#if orders.total}<span class="sum"><span class="ui-num">{count(orders.total)}</span> total{#if spent}{' · paid '}<span class="ui-num">{price(spent, currency)}</span> in these{/if}</span>{/if}
    </h3>
    {#if orders.items.length === 0}
      <p class="box-none">No orders.</p>
    {:else}
      <table class="adm-table stack">
        <thead><tr><th>Item</th><th>When</th><th>Note</th><th class="num">Amount</th><th>Status</th></tr></thead>
        <tbody>
          {#each orders.items as o (o.id)}
            {@const r = orderRow(o, accountId, iso)}
            <tr>
              <td class="pk"><strong><bdi>{iso(o.itemName)}</bdi></strong></td>
              <td data-l="When" class="mono">{dateTime(o.createdAt)}</td>
              <td data-l="Note" class="dim">{r.note ?? ''}</td>
              <td data-l="Amount" class="num">{r.received ? 'Gift' : price(o.paidTotalCents ?? o.amountCents, o.paidCurrency ?? o.currency)}</td>
              <td data-l="Status">{orderStatusText(o.status)}</td>
            </tr>
          {/each}
        </tbody>
      </table>
    {/if}
  {/if}
</Box>

<GiveSubscription bind:this={give} {accountId} ongiven={refreshSubs} />

<style>
  .sum { margin-left: auto; font-weight: 500; letter-spacing: 0; text-transform: none; color: var(--dim); }
  td strong { font-size: var(--t-small); }
  .adm-table { border-top: 0; }
  .renewal { margin: 0 0 8px; font-size: var(--t-small); color: var(--muted); }
</style>
