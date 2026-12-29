<script lang="ts">
  // Admin: every order, newest first (shop.orders), in a dense table: when, buyer, item, amount,
  // state, gift. Narrowed by state, item or account; the filters, the page and the picked order
  // (?status= ?item= ?account= ?page= ?order=) live in the address. The picked order opens in the
  // inspector: who paid, who got it, the amounts, the provider's transaction, the dates and the refund
  // reason staff gave. With shop.refund a paid order can be refunded with a reason: the provider is asked for a full
  // refund and the cosmetics are taken back at once. Buyers never see that reason. An order paid after
  // its item had sold out refunds itself; staff do it when the provider refused (the panel says so). The account
  // filter is a people filter (UserFilter): focused empty, the buyers with the most orders in this
  // state and item; typing, the people search.
  import { goto } from '$app/navigation';
  import { page as route } from '$app/state';
  import { tick } from 'svelte';
  import { ApiError, fetchWith, gql } from '$lib/api';
  import UserFilter from '$lib/components/UserFilter.svelte';
  import type { Person } from '$lib/components/user-filter';
  import { looksLikeId } from '$lib/admin/audit';
  import { orderFilters, ordersHref, pageRange } from '$lib/admin/shop-orders';
  import Split from '$lib/admin/ui/Split.svelte';
  import { gridKeys } from '$lib/admin/ui/pick';
  import Icon from '$lib/components/Icon.svelte';
  import IconButton from '$lib/components/IconButton.svelte';
  import State from '$lib/components/State.svelte';
  import { clean, clock, count, date, dateTime, iso } from '$lib/format';
  import type { OrderStatus as Status } from '$lib/gql/graphql';
  import { ADMIN_ORDERS, ORDER_TOP_BUYERS, REFUND_ORDER, REFUND_ORDER_LINE, SHOP_ITEMS } from '$lib/queries';
  import Gate from '$lib/shop/Gate.svelte';
  import { loadShopCounts } from '$lib/shop/counts.svelte';
  import { lineStatusText, price, providerName, staffMessage, staffOrderText, type LineStatus } from '$lib/shop/shop';
  import LoadGate from '$lib/tool/LoadGate.svelte';
  import Bar from '$lib/admin/ui/Bar.svelte';
  import Segmented from '$lib/components/Segmented.svelte';
  import ReasonDialog from '$lib/tool/ReasonDialog.svelte';
  import { loader } from '$lib/tool/loader.svelte';
  import { notify } from '$lib/tool/notices.svelte';
  import { can } from '$lib/tool/session.svelte';

  const PER = 25;
  // Seeing orders is shop.orders; refunding one is shop.refund (the page is read-only without it).
  const canRefund = $derived(can('shop.refund'));
  type Row = NonNullable<Awaited<ReturnType<typeof ask>>['items']>[number];
  const ask = async (status: Status | null, itemId: string, accountId: string, page: number, f?: typeof fetch) =>
    (await gql(ADMIN_ORDERS, { status, itemId: itemId || null, accountId: accountId || null, page, perPage: PER }, f)).orders;

  // Filters, page and picked order come from the address; each is its own derived value so
  // picking an order does not load the list again.
  const status = $derived(orderFilters(route.url.searchParams).status);
  const itemId = $derived(orderFilters(route.url.searchParams).item);
  const accountId = $derived(orderFilters(route.url.searchParams).account);
  const pageNo = $derived(orderFilters(route.url.searchParams).page);
  const pickedId = $derived(route.url.searchParams.get('order'));
  function go(patch: Parameters<typeof ordersHref>[1]) {
    void goto(ordersHref(route.url, patch), { replaceState: true, keepFocus: true, noScroll: true });
  }

  // The account filter's name: from a row the staff member clicked (else the filter looks it up).
  let known = $state<Record<string, string>>({});
  const topBuyers = async (signal: AbortSignal): Promise<Person[]> =>
    (await gql(ORDER_TOP_BUYERS, { status: status || null, itemId: itemId || null, limit: 5 }, fetchWith(signal))).orderTopBuyers;

  let target = $state<Row | null>(null);
  let refund: ReasonDialog;

  const items = loader(async ({ fetch }) => (await gql(SHOP_ITEMS, { all: true }, fetch)).shopItems);
  const L = loader(async ({ fetch }) => ask(status || null, itemId, accountId, pageNo, fetch));

  const picked = $derived(L.data?.items.find((o) => o.id === pickedId) ?? null);

  async function doRefund(reason: string) {
    if (!target) return;
    const row = target;
    try {
      const r = await gql(REFUND_ORDER, { id: row.id, reason });
      notify(`${iso(row.itemName)} refunded.${row.soldOut ? '' : ' Cosmetics revoked.'}`);
      L.set(L.data ? { ...L.data, items: L.data.items.map((o) => (o.id === r.refundOrder.id ? r.refundOrder : o)) } : null);
      loadShopCounts();
    } catch (e) {
      // The dialog says why. When the order changed under us (refunded already, a refund running), show its real state.
      if (e instanceof ApiError && ['already_refunded', 'refund_in_progress', 'refund_failed'].includes(e.code)) void L.reload();
      throw e;
    }
  }

  // One line of a cart order, refunded on its own (same reason dialog; the provider refunds that line's amount).
  let lineTarget = $state<{ order: Row; line: Row['lines'][number] } | null>(null);
  let refundLine: ReasonDialog;
  async function doRefundLine(reason: string) {
    if (!lineTarget) return;
    const { order, line } = lineTarget;
    try {
      const r = await gql(REFUND_ORDER_LINE, { orderId: order.id, lineId: line.id, reason });
      notify(`${iso(line.itemName)} refunded.${line.status === 'UNFULFILLED' ? '' : ' Cosmetics revoked.'}`);
      L.set(L.data ? { ...L.data, items: L.data.items.map((o) => (o.id === r.refundOrderLine.id ? r.refundOrderLine : o)) } : null);
      loadShopCounts();
    } catch (e) {
      if (e instanceof ApiError && ['already_refunded', 'refund_in_progress', 'refund_failed'].includes(e.code)) void L.reload();
      throw e;
    }
  }
  const lineRefundable = (o: Row, l: Row['lines'][number]) => o.status === 'PAID' && (l.status === 'GRANTED' || l.status === 'UNFULFILLED');

  const amount = (o: Row) =>
    o.status === 'PAID' || o.status === 'REFUNDED' ? price(o.paidTotalCents ?? o.amountCents, o.paidCurrency ?? o.currency) : price(o.amountCents, o.currency);
  const filtered = $derived(!!status || !!itemId || !!accountId);
  const STATES: { value: Status | ''; label: string }[] = [
    { value: '', label: 'All' },
    { value: 'PAID', label: 'Paid' },
    { value: 'PENDING', label: 'Pending' },
    { value: 'REFUNDED', label: 'Refunded' },
    { value: 'FAILED', label: 'Not completed' },
  ];
  const gone = 'Deleted account';

  let body = $state<HTMLElement>();
  function pick(id: string | null) {
    go({ order: id });
  }
  // Closing the inspector puts focus back on the order's row.
  function unpick() {
    const id = pickedId;
    pick(null);
    void tick().then(() => body?.querySelector<HTMLElement>(`[data-item="${CSS.escape(id ?? '')}"]`)?.focus());
  }
  function onkeydown(e: KeyboardEvent) {
    if (e.key !== 'Escape' || !pickedId || e.defaultPrevented || document.querySelector('dialog[open]')) return;
    if ((e.target as HTMLElement | null)?.closest('input, textarea, select')) return;
    e.preventDefault();
    unpick();
  }
  function rowKey(e: KeyboardEvent, id: string) {
    if ((e.key === 'Enter' || e.key === ' ') && e.target === e.currentTarget) {
      e.preventDefault();
      pick(id);
    }
  }
  function byAccount(a: { id: string; displayName: string }) {
    known[a.id] = a.displayName;
    go({ account: a.id });
  }
</script>

<svelte:head><title>{picked ? `${clean(picked.itemName)} - Orders` : 'Orders'} - Admin - cyex.tv</title></svelte:head>

<svelte:window {onkeydown} />

<Gate permission="shop.orders">
  <Split label="Order" open={!!picked} onclose={() => pick(null)}>
    <Bar title="Orders" count={L.data ? `${count(L.data.total)} ${L.data.total === 1 ? 'order' : 'orders'}` : null}>
      {#snippet tools()}
        <Segmented label="Status" size="s" options={STATES} value={status} onchange={(v) => go({ status: v })} />
        <label class="tb">
          <span class="sr-only">Item</span>
          <select class="ui-input" value={itemId} onchange={(e) => go({ item: e.currentTarget.value })}>
            <option value="">Any item</option>
            {#each items.data ?? [] as i (i.id)}<option value={i.id}>{clean(i.name)}</option>{/each}
          </select>
        </label>
        <UserFilter label="Account" hideLabel placeholder="Any account" value={accountId} onchange={(id) => go({ account: id || null })}
          top={topBuyers} topKey="{status}|{itemId}" topLabel="Most orders" name={known[accountId] ?? null}
          ids={(t) => (looksLikeId(t) ? t.toUpperCase() : null)} />
      {/snippet}
    </Bar>

    <LoadGate source={L} label="Loading orders…">
      {#snippet children(r)}
        {#if !r.items.length}
          <State title={filtered ? 'No orders match.' : 'No orders yet.'}>
            {filtered ? 'Try another status, item, or account.' : 'Orders appear here once someone starts checkout.'}
            {#snippet actions()}{#if filtered}<button class="ui-btn secondary" type="button" onclick={() => go({ status: null, item: null, account: null })}>Clear filters</button>{/if}{#if pageNo > 1}<button class="ui-btn secondary" type="button" onclick={() => go({ page: 1 })}>First page</button>{/if}{/snippet}
          </State>
        {:else}
          {@const rg = pageRange(pageNo, PER, r.total, r.items.length)}
          <div class="tablebox">
          <table class="adm-table stack">
            <thead>
              <tr><th class="when">When</th><th class="buyer">Buyer</th><th>Item</th><th class="num" style="width:76px">Amount</th><th style="width:88px">Status</th><th class="sec" style="width:96px">Gift</th></tr>
            </thead>
            <tbody bind:this={body} use:gridKeys={'tr[data-item]'}>
              {#each r.items as o, n (o.id)}
                <tr data-row data-item={o.id} aria-current={o.id === pickedId ? 'true' : undefined} tabindex={(picked ? o.id === pickedId : n === 0) ? 0 : -1}
                  onclick={() => pick(o.id)} onkeydown={(e) => rowKey(e, o.id)}>
                  <td class="dim mono" data-l="When">{date(o.createdAt)}<span class="tm"> {clock(o.createdAt)}</span></td>
                  <td class="ell" data-l="Buyer"><bdi>{o.buyer ? clean(o.buyer.displayName) : gone}</bdi></td>
                  <td class="ell pk" data-l="Item"><bdi>{clean(o.itemName)}</bdi></td>
                  <td class="num" data-l="Amount">{amount(o)}</td>
                  <td class="ell" data-l="State"><span class="adm-flags"><span class:ok={o.status === 'PAID' && !o.soldOut} class:warn={o.status === 'FAILED' || (o.status === 'PAID' && o.soldOut)}>{staffOrderText(o)}</span></span></td>
                  <td class="ell dim sec" data-l="Gift">{#if o.gift}<bdi>{o.recipient ? clean(o.recipient.displayName) : gone}</bdi>{:else}-{/if}</td>
                </tr>
              {/each}
            </tbody>
          </table>
          </div>
          {#if rg.pages > 1}
            <nav class="adm-pager" aria-label="Pages">
              <button class="ui-btn secondary small" type="button" disabled={pageNo <= 1} onclick={() => go({ page: pageNo - 1 })}><Icon name="chevron-left" size={14} />Previous</button>
              <span>{count(rg.from)}-{count(rg.to)} of {count(r.total)}</span>
              <button class="ui-btn secondary small" type="button" disabled={pageNo >= rg.pages} onclick={() => go({ page: pageNo + 1 })}>Next<Icon name="chevron-right" size={14} /></button>
            </nav>
          {/if}
        {/if}
      {/snippet}
    </LoadGate>

    {#snippet empty()}
      <div class="adm-ip-head"><span class="adm-label">Order</span></div>
      <p class="none">Select an order to view payment details and the recipient, or to refund it.</p>
    {/snippet}

    {#snippet panel()}
      {#if picked}
        {@const o = picked}
        <div class="adm-ip-head">
          <span class="adm-label">Order</span>
          <IconButton label="Close" icon="x" size="s" tip="bottom-end" onclick={unpick} />
        </div>
        <div class="adm-ip-body">
          <section class="adm-sec">
            <h2 class="adm-name"><bdi>{clean(o.itemName)}</bdi></h2>
            <p class="adm-flags"><span class:ok={o.status === 'PAID' && !o.soldOut} class:warn={o.status === 'FAILED' || (o.status === 'PAID' && o.soldOut)}>{staffOrderText(o)}</span><span class="adm-num">{amount(o)}</span></p>
            {#if o.soldOut && o.status === 'PAID'}
              <!-- A refund being sent has its reason; a refused one lost it. -->
              <p class="flag" role="note"><Icon name="flag" size={14} />This had sold out before the payment arrived, so it gave nothing. {o.refundReason ? 'Its refund is being sent.' : `Its refund was refused by ${providerName(o.provider)}: send it again, or refund it in your payment dashboard.`}</p>
            {/if}
            {#if o.refundRejectedAt}
              <p class="flag" role="note"><Icon name="flag" size={14} />This refund was rejected by {providerName(o.provider)} on {dateTime(o.refundRejectedAt)}. {o.soldOut ? 'It had sold out, so the buyer has neither the item nor the money.' : 'The cosmetics remain revoked.'} Check the transaction in your payment dashboard.</p>
            {/if}
          </section>
          <section class="adm-sec">
            <h3 class="adm-label">People</h3>
            <dl class="adm-kv">
              <dt>Buyer</dt>
              <dd class="txt">{#if o.buyer}<button class="link" type="button" title="Show this account’s orders" onclick={() => byAccount(o.buyer!)}><bdi>{clean(o.buyer.displayName)}</bdi></button>{:else}{gone}{/if}</dd>
              <dt>Recipient</dt>
              <dd class="txt">{#if o.recipient}<button class="link" type="button" title="Show this account’s orders" onclick={() => byAccount(o.recipient!)}><bdi>{clean(o.recipient.displayName)}</bdi></button>{:else}{gone}{/if}{#if o.gift}{" "}(gift){/if}</dd>
            </dl>
          </section>
          <section class="adm-sec">
            <h3 class="adm-label">Payment</h3>
            <dl class="adm-kv">
              <dt>Price at checkout</dt><dd>{price(o.amountCents, o.currency)}</dd>
              {#if o.paidTotalCents != null}<dt>Paid (tax included)</dt><dd>{price(o.paidTotalCents, o.paidCurrency ?? o.currency)}</dd>{/if}
              {#if o.providerTransactionId}<dt>{o.provider === 'polar' || o.provider === 'stripe' ? `${providerName(o.provider)} checkout` : o.provider === 'retired' ? `${providerName(o.provider)} transaction` : 'Transaction ID'}</dt><dd class="mono">{o.providerTransactionId}</dd>{/if}
              <dt>Order ID</dt><dd class="mono">{o.id}</dd>
            </dl>
          </section>
          <section class="adm-sec">
            <h3 class="adm-label">Dates</h3>
            <dl class="adm-kv">
              <dt>Started</dt><dd class="mono">{dateTime(o.createdAt)}</dd>
              {#if o.paidAt}<dt>Paid</dt><dd class="mono">{dateTime(o.paidAt)}</dd>{/if}
              {#if o.refundedAt}<dt>Refunded</dt><dd class="mono">{dateTime(o.refundedAt)}</dd>{/if}
              {#if o.failedAt}<dt>Not completed</dt><dd class="mono">{dateTime(o.failedAt)}</dd>{/if}
            </dl>
          </section>
          {#if o.cart && o.lines.length}
            <section class="adm-sec">
              <h3 class="adm-label">Items in this order <span class="n">{count(o.lines.length)}</span></h3>
              <ul class="lines" aria-label="Items in this order">
                {#each o.lines as l (l.id)}
                  <li>
                    <div class="lrow">
                      <span class="lname"><bdi>{clean(l.itemName)}</bdi><span class="lfor">{l.gift ? 'Gift for ' : 'For '}{#if l.recipient}<button class="link" type="button" title="Show this account’s orders" onclick={() => byAccount(l.recipient!)}><bdi>{clean(l.recipient.displayName)}</bdi></button>{:else}{gone}{/if}</span></span>
                      <span class="adm-num">{price(l.amountCents, o.currency)}</span>
                    </div>
                    <div class="lrow">
                      <span class="adm-flags"><span class:ok={l.status === 'GRANTED'} class:warn={l.status === 'UNFULFILLED'}>{lineStatusText(l.status as LineStatus, true, !!l.refundReason)}</span></span>
                      {#if canRefund && lineRefundable(o, l)}
                        <button class="ui-btn danger small" type="button" aria-label="Refund {clean(l.itemName)}{l.gift && l.recipient ? ` for ${clean(l.recipient.displayName)}` : ''}" onclick={() => { lineTarget = { order: o, line: l }; refundLine.open(); }}>Refund</button>
                      {/if}
                    </div>
                    {#if l.unfulfilledReason}<p class="reason"><bdi>{clean(l.unfulfilledReason)}</bdi></p>{/if}
                    {#if l.refundReason}<p class="reason">Refund reason: <bdi>{clean(l.refundReason)}</bdi></p>{/if}
                  </li>
                {/each}
              </ul>
            </section>
          {/if}
          {#if o.refundReason}
            <section class="adm-sec">
              <h3 class="adm-label">Refund reason <span class="n">Staff only</span></h3>
              <p class="reason"><bdi>{clean(o.provider === 'retired' ? o.refundReason.replace(/^\S+ (chargeback|refund)$/, 'Closed provider $1') : o.refundReason)}</bdi></p>
            </section>
          {/if}
          {#if o.status === 'PAID' && canRefund}
            <section class="adm-sec">
              <div class="adm-acts">
                <button class="ui-btn danger small" type="button" onclick={() => { target = o; refund.open(); }}>Refund</button>
              </div>
              <p class="ui-hint">{o.cart ? 'Refunds every item not refunded yet' : 'Refunds the full amount'} with the provider that took the payment{o.soldOut ? '' : ' and revokes the cosmetics'}.</p>
            </section>
          {/if}
        </div>
      {/if}
    {/snippet}
  </Split>

  <ReasonDialog bind:this={refund} title={target ? `Refund ${iso(target.itemName)}` : 'Refund'} hint="Staff only. Hidden from the buyer. 1 to 500 characters." action="Refund" danger max={500} describe={staffMessage} onsubmit={doRefund} />
  <ReasonDialog bind:this={refundLine} title={lineTarget ? `Refund ${iso(lineTarget.line.itemName)}${lineTarget.line.gift && lineTarget.line.recipient ? ` for ${iso(lineTarget.line.recipient.displayName)}` : ''}` : 'Refund'} hint="Staff only. Hidden from the buyer. 1 to 500 characters." action="Refund" danger max={500} describe={staffMessage} onsubmit={doRefundLine} />
</Gate>

<style>
  .stack { table-layout: fixed; }
  /* Names first: the buyer gets a share of the row, not a sliver. Where the list is narrow (the
     inspector open beside it, 1280px windows) the gift column and the time go; both are in the
     inspector (Got it … (gift), Dates). */
  .tablebox { container-type: inline-size; }
  .when { width: 136px; }
  .buyer { width: 24%; }
  /* A cart's total can be wider than one item's price: it stays on one line. */
  td.num { white-space: nowrap; }
  @media (min-width: 720px) {
    @container (max-width: 759.98px) {
      .sec, .tm { display: none; }
      .when { width: 100px; }
    }
  }
  tr[aria-current='true'] .pk { font-weight: 700; }
  .tb { display: block; min-width: 0; }
  .tb select { width: auto; min-width: 150px; max-width: 100%; }
  .none { margin: 0; padding: 16px; font-size: var(--t-small); color: var(--dim); }
  .flag { display: flex; align-items: flex-start; gap: 8px; margin: 0; font-size: var(--t-small); font-weight: 600; }
  .flag :global(svg) { flex: none; margin-top: 2px; color: var(--red); }
  .lines { list-style: none; margin: 0; padding: 0; display: grid; border-top: 1px solid var(--border); }
  .lines li { display: grid; gap: 4px; padding: 8px 0; border-bottom: 1px solid var(--border); }
  .lfor { display: block; font-size: var(--t-fine); font-weight: 400; color: var(--muted); }
  .lrow { display: flex; align-items: center; justify-content: space-between; gap: 12px; min-width: 0; }
  .lname { min-width: 0; font-size: var(--t-small); font-weight: 600; overflow-wrap: anywhere; }
  .reason { margin: 0; font-size: var(--t-small); overflow-wrap: anywhere; }
  .link { padding: 0; border: 0; background: none; font: inherit; font-weight: 600; color: var(--accent-text); cursor: pointer; text-align: right; }
  .link:focus-visible { outline: 2px solid var(--focus-ring); outline-offset: 2px; border-radius: var(--radius-sm); }
  /* Phones: each row stacks, its cells labelled. */
  @media (max-width: 719.98px) {
    .tb, .tb select { width: 100%; }
  }
</style>
