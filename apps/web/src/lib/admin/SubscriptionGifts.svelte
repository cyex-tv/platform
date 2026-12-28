<script lang="ts">
  // Gifted subscriptions an account bought or got (ADR 0053), on the staff account page: both
  // directions, the buyer always named (an anonymous gift only hides it from the recipient), what
  // was paid, through whom, and where each stands. With subscriptions.refund a paid one has Refund: its
  // provider is asked for a full refund and the row reads "Refund requested" until the webhook confirms it, which
  // takes the recipient's gifted days back. Staff who only read billing see the list without it.
  import { tick } from 'svelte';
  import { ApiError, gql } from '$lib/api';
  import type { AccountSubscriptionGiftsQuery } from '$lib/gql/graphql';
  import { ACCOUNT_SUBSCRIPTION_GIFTS, REFUND_SUBSCRIPTION_GIFT } from '$lib/queries';
  import { clean, dateTime } from '$lib/format';
  import { price, providerName } from '$lib/shop/shop';
  import { giftLength } from '$lib/subscription/hub';
  import { can } from '$lib/tool/session.svelte';
  import ReasonDialog from '$lib/tool/ReasonDialog.svelte';
  import { notify } from '$lib/tool/notices.svelte';
  import { pollAgain } from './refund-poll';
  import { giftRefundMessage, giftRefundable, giftStatusDetail, giftStatusText, giftStatusTone } from './subscription-gifts';

  type Gift = AccountSubscriptionGiftsQuery['accountSubscriptionGifts'][number];
  type Party = Gift['buyer'];
  let { accountId }: { accountId: string } = $props();

  let rows = $state<Gift[] | null>(null);
  let problem = $state(false);
  let target = $state<Gift | null>(null);
  let refund: ReasonDialog;
  let seq = 0;
  let table = $state<HTMLTableElement>();
  let focusRow: string | null = null;
  let polls = $state(0); // bumped by each refund, so the look-again timers start over
  const canRefund = $derived(can('subscriptions.refund'));

  async function load(quiet = false) {
    const mine = ++seq;
    if (!quiet) problem = false;
    try {
      const r = await gql(ACCOUNT_SUBSCRIPTION_GIFTS, { accountId });
      if (mine === seq) rows = r.accountSubscriptionGifts;
    } catch {
      if (mine === seq && !quiet) problem = true;
    }
  }
  $effect(() => {
    void accountId;
    rows = null;
    load();
  });

  // A requested refund turns Refunded when Polar's webhook arrives: look again a few times.
  const waiting = $derived(!!rows?.some((g) => !!g.refundRequestedAt && g.status !== 'REFUNDED'));
  $effect(() => {
    void polls;
    if (waiting) return pollAgain(() => void load(true));
  });

  // The Refund button is gone once it worked, and the dialog gives focus back to it: put it on the row's status instead.
  function closed() {
    const id = focusRow;
    focusRow = null;
    if (id) void tick().then(() => [...(table?.querySelectorAll<HTMLElement>('td[data-status]') ?? [])].find((td) => td.dataset.status === id)?.focus());
  }

  const who = (p: Party) => (p ? clean(p.displayName) : 'Deleted account');
  const amount = (g: Gift) => (g.amountCents != null && g.currency ? price(g.amountCents, g.currency) : '');

  async function doRefund(reason: string) {
    if (!target) return;
    const row = target;
    try {
      const r = await gql(REFUND_SUBSCRIPTION_GIFT, { giftId: row.id, reason });
      const now = r.refundSubscriptionGift;
      rows = rows?.map((g) => (g.id === now.id ? now : g)) ?? null;
      focusRow = row.id;
      polls++;
      notify('Refund requested. The gifted days are taken back when the payment provider confirms it.');
    } catch (e) {
      // The dialog says why. When the gift changed under us, or Polar didn't answer (it stays
      // "Refund requested"), show its real state.
      if (e instanceof ApiError && ['already_refunded', 'refund_in_progress', 'refund_failed', 'no_gift'].includes(e.code)) void load();
      throw e;
    }
  }
</script>

<h3 class="box-sub">Subscription gifts</h3>
{#if problem}
  <p class="box-none">Couldn’t load the gifts. <button class="link" type="button" onclick={() => load()}>Try again</button></p>
{:else if !rows}
  <p class="box-none">Loading gifts…</p>
{:else if rows.length === 0}
  <p class="box-none">No subscription gifts.</p>
{:else}
  <!-- Between a phone and a wide screen the side rails leave this table less room than its columns need: it scrolls inside itself. -->
  <div class="scroll">
  <table class="adm-table stack" data-testid="subscription-gifts" bind:this={table}>
    <thead><tr><th>When</th><th>Gift</th><th>From</th><th>To</th><th class="num">Amount</th><th>Status</th>{#if canRefund}<th><span class="sr">Actions</span></th>{/if}</tr></thead>
    <tbody>
      {#each rows as g (g.id)}
        {@const paid = amount(g)}
        {@const detail = giftStatusDetail(g)}
        <tr>
          <td class="pk mono nowrap">{dateTime(g.paidAt ?? g.createdAt)}</td>
          <td data-l="Gift" class="nowrap">{giftLength(g.kind)}</td>
          <td data-l="From">
            <span class="who"><bdi>{who(g.buyer)}</bdi>{#if g.buyer?.id === accountId || g.anonymous}<small>{g.buyer?.id === accountId ? 'this account' : ''}{g.buyer?.id === accountId && g.anonymous ? ' · ' : ''}{g.anonymous ? 'anonymous' : ''}</small>{/if}</span>
          </td>
          <td data-l="To"><span class="who"><bdi>{who(g.recipient)}</bdi>{#if g.recipient?.id === accountId}<small>this account</small>{/if}</span></td>
          <td data-l={paid ? 'Amount' : undefined} class="num nowrap">{paid}{#if paid}<small class="why">{providerName(g.provider)}</small>{/if}</td>
          <td data-l="Status" data-status={g.id} class="stcell" tabindex="-1" title={detail || undefined}>
            <span class="st {giftStatusTone(g)}">{giftStatusText(g)}</span>{#if detail}<small class="why">{detail}</small>{/if}
          </td>
          {#if canRefund}
            <td data-l={giftRefundable(g) ? 'Actions' : undefined} class="act">
              {#if giftRefundable(g)}
                <button class="ui-btn danger small" type="button" onclick={() => { target = g; refund.open(); }}>Refund</button>
              {/if}
            </td>
          {/if}
        </tr>
      {/each}
    </tbody>
  </table>
  </div>
  {#if canRefund}
    <p class="ui-hint">Refunds the full payment through the payment provider. The recipient’s gifted days are taken back when it’s confirmed. Anonymous only hides the buyer from the recipient.</p>
  {/if}
{/if}

<ReasonDialog
  bind:this={refund}
  title={target ? `Refund ${amount(target) || 'gift'} (${giftLength(target.kind)}) to ${who(target.recipient)}` : 'Refund gift'}
  hint="Staff only. Hidden from the buyer and the recipient. 1 to 500 characters."
  action="Refund"
  danger
  max={500}
  describe={giftRefundMessage}
  onsubmit={doRefund}
  onclose={closed}
/>

<style>
  .act { text-align: right; }
  .who { display: grid; min-width: 64px; overflow-wrap: anywhere; }
  .who small { font-size: var(--t-fine); color: var(--dim); white-space: nowrap; }
  .nowrap { white-space: nowrap; }
  .scroll { overflow-x: auto; overscroll-behavior-x: contain; }
  /* Seven columns: a little less room between them, so the table fits beside the rails at 1280. */
  .scroll :global(.adm-table th:not(:first-child):not(:last-child)), .scroll :global(.adm-table td:not(:first-child):not(:last-child)) { padding-inline: 8px; }
  .stcell:focus-visible { outline: 2px solid var(--focus-ring); outline-offset: -2px; border-radius: var(--radius-sm); }
  .st { font-size: var(--t-fine); font-weight: 500; color: var(--text); white-space: nowrap; }
  .st.muted { color: var(--muted); }
  .st.bad { color: var(--red); font-weight: 600; }
  .why { display: block; font-size: var(--t-fine); color: var(--muted); white-space: nowrap; }
  @media (max-width: 719.98px) { .who { min-width: 0; text-align: right; } }
  .link { padding: 0; border: 0; background: none; font: inherit; font-weight: 600; color: var(--accent-text); cursor: pointer; }
  .link:focus-visible { outline: 2px solid var(--focus-ring); outline-offset: 2px; border-radius: var(--radius-sm); }
  .sr { position: absolute; width: 1px; height: 1px; overflow: hidden; clip-path: inset(50%); white-space: nowrap; }
  .ui-hint { margin: 8px 0 0; }
</style>
