<script lang="ts">
  // The admin overview: what needs you (one strip of figures: uploads waiting, open reports and
  // the shop's day, each a link to its page, then the next few uploads and reported emotes as
  // small tiles that open them) and recent staff activity (the audit log's latest rows). Every
  // part asks only for what your roles allow and fails on its own. The sections themselves are in
  // the rail, so the page does not list them again.
  import { gql } from '$lib/api';
  import { clean, clock, count, date, dateTime, tally } from '$lib/format';
  import Icon from '$lib/components/Icon.svelte';
  import type { AdminOrdersQuery, AuditQuery, ReportQueueQuery, ReviewQueueQuery } from '$lib/gql/graphql';
  import { ADMIN_ORDERS, AUDIT, REPORT_QUEUE, REVIEW_QUEUE, START_AVIF_BACKFILL } from '$lib/queries';
  import { pictureFor, ready, size } from '$lib/emote';
  import { display } from '$lib/dpr.svelte';
  import { canAny } from '$lib/tool/can-any';
  import { can } from '$lib/tool/session.svelte';
  import { fail, notify } from '$lib/tool/notices.svelte';
  import { ApiError } from '$lib/api';
  import Confirm from '$lib/tool/Confirm.svelte';
  import { price } from '$lib/shop/shop';
  import { actionText } from '$lib/admin/audit';
  import AccountLink from '$lib/admin/AccountLink.svelte';
  import { reviewWaiting } from '$lib/admin/review-count';
  import { adminCounts } from '$lib/admin/shell/counts';
  import { quiet } from '$lib/quiet';
  import PanelState from '$lib/admin/ui/PanelState.svelte';

  const review = can('emotes.review');
  const reports = review || can('emotes.takedown') || can('reports.manage');
  const auditOk = can('audit.view');
  const ordersOk = can('shop.orders');
  const maintenance = canAny('roles.manage', 'site.backfill');

  // The open-ticket counts come from the admin layout, which already asks for them for the rail.
  const shared = adminCounts();
  const counts = $derived(shared?.data ?? null);
  let nextReview = $state<ReviewQueueQuery['reviewQueue']['items'] | null>(null);
  let nextReports = $state<ReportQueueQuery['reportQueue']['items'] | null>(null);
  let recent = $state<AuditQuery['auditLog'] | null>(null);
  let orders = $state<AdminOrdersQuery['orders']['items'] | null>(null);
  const NEXT = 6;

  // A request that failed: its figures show a dash and a retry line, not a skeleton for ever.
  const countsFailed = $derived(shared?.failed ?? false);
  let ordersFailed = $state(false);

  function loadOrders() {
    ordersFailed = false;
    void quiet(gql(ADMIN_ORDERS, { page: 1, perPage: 100 }).then((r) => (orders = r.orders.items)), 'overview orders', () => (ordersFailed = true));
  }
  function retry() {
    if (countsFailed) shared?.reload();
    if (ordersFailed) loadOrders();
  }

  $effect(() => {
    if (review) void quiet(gql(REVIEW_QUEUE, { page: 1, perPage: NEXT, filter: null }).then((r) => (nextReview = r.reviewQueue.items)), 'overview review');
    if (reports) void quiet(gql(REPORT_QUEUE, { page: 1, perPage: 40 }).then((r) => (nextReports = r.reportQueue.items)), 'overview reports');
    if (auditOk) void quiet(gql(AUDIT, { limit: 8 }).then((r) => (recent = r.auditLog)), 'overview audit');
    if (ordersOk) loadOrders();
  });
  // Maintenance: the one-off AVIF clean-up (the worker removes stored AVIF stills larger than their WebP).
  let cleaning = $state(false);
  async function startCleanup() {
    cleaning = true;
    try {
      await gql(START_AVIF_BACKFILL, {});
      notify('Clean-up started.');
    } catch (e) {
      if (e instanceof ApiError && e.code === 'avif_backfill_running') notify('The clean-up is already running.', true);
      else fail(e);
    } finally {
      cleaning = false;
    }
  }

  // Reports come one row per report: the next emotes with open reports, how many each.
  const reported = $derived.by(() => {
    if (!nextReports) return null;
    const by = new Map<string, { emote: NonNullable<(typeof nextReports)[number]['emote']>; n: number; reason: string }>();
    for (const r of nextReports) {
      if (!r.emote) continue;
      const g = by.get(r.emote.id);
      if (g) g.n++;
      else by.set(r.emote.id, { emote: r.emote, n: 1, reason: r.reason });
    }
    return [...by.values()].slice(0, NEXT);
  });

  // The shop today (local day): orders started, paid, revenue by currency, refunds.
  const today = $derived.by(() => {
    if (!orders) return null;
    const start = new Date();
    start.setHours(0, 0, 0, 0);
    const t0 = start.getTime();
    const mine = orders.filter((o) => Date.parse(o.createdAt) >= t0);
    const paid = orders.filter((o) => o.paidAt && Date.parse(o.paidAt) >= t0);
    const refunded = orders.filter((o) => o.refundedAt && Date.parse(o.refundedAt) >= t0);
    const sums = new Map<string, number>();
    for (const o of paid) {
      const cur = o.paidCurrency ?? o.currency;
      sums.set(cur, (sums.get(cur) ?? 0) + (o.paidTotalCents ?? o.amountCents));
    }
    return { started: mine.length, paid: paid.length, refunded: refunded.length, revenue: [...sums].map(([c, cents]) => price(cents, c)) };
  });

  const loaded = $derived(counts !== null);
  const waiting = $derived(reviewWaiting(counts, can) ?? 0);
  const open = $derived(counts?.reportQueue?.total ?? 0);
  const thumb = (e: Parameters<typeof size>[0]) => {
    const d = size(e);
    const w = Math.round((44 * d.width) / d.height);
    return { d, w, pic: pictureFor(e, display.dpr, false, w) };
  };
</script>

<svelte:head><title>Admin - cyex.tv</title></svelte:head>

<div class="ov">
  <header class="head">
    <h1>Overview</h1>
  </header>

  {#if review || reports || ordersOk}
    <section class="needs" aria-labelledby="ov-needs">
      <h2 class="adm-label" id="ov-needs">Needs you</h2>
      <ul class="strip">
        {#if review}
          <li><a class="fig" href="/admin/review">
            <span class="adm-label"><Icon name="inbox" size={14} />Review</span>
            <span class="num" class:some={waiting > 0} title={loaded ? count(waiting) : undefined}>{#if loaded}{tally(waiting)}{:else if countsFailed}–{:else}<span class="ph ui-skeleton"></span>{/if}</span>
            <span class="sub">{waiting ? 'waiting for a verdict' : 'nothing waiting'}</span>
          </a></li>
        {/if}
        {#if reports}
          <li><a class="fig" href="/admin/reports">
            <span class="adm-label"><Icon name="flag" size={14} />Reports</span>
            <span class="num" class:some={open > 0} title={loaded ? count(open) : undefined}>{#if loaded}{tally(open)}{:else if countsFailed}–{:else}<span class="ph ui-skeleton"></span>{/if}</span>
            <span class="sub">{open ? 'open, oldest first' : 'none open'}</span>
          </a></li>
        {/if}
        {#if ordersOk}
          <li><a class="fig" href="/admin/shop/orders">
            <span class="adm-label"><Icon name="list" size={14} />Shop today</span>
            <span class="num quiet">{#if today}{count(today.paid)}{:else if ordersFailed}–{:else}<span class="ph ui-skeleton"></span>{/if}</span>
            <span class="sub">{today ? `paid, ${today.revenue.join(' + ') || '0'} tax included${today.refunded ? `, ${count(today.refunded)} refunded` : ''}` : 'paid'}</span>
          </a></li>
        {/if}
      </ul>
      {#if (countsFailed && !loaded) || (ordersFailed && !today)}
        <PanelState problem={true} what={countsFailed && ordersFailed ? 'the figures' : countsFailed ? 'the review and report counts' : 'the shop figures'} onretry={retry} />
      {/if}

      {#if review && nextReview?.length}
        <div class="next">
        <h3 class="adm-label" id="ov-next-review">Next in review</h3>
        <ul class="adm-sheet tiles" aria-labelledby="ov-next-review">
          {#each nextReview as e (e.id)}
            <li>
              <a class="adm-cell tile" href="/admin/review?q={encodeURIComponent(e.name)}">
                <span class="pic">{#if ready(e)}{@const t = thumb(e)}<img src={t.pic.src} srcset={t.pic.srcset} sizes={t.pic.srcset ? `${t.w}px` : undefined} width={t.d.width} height={t.d.height} alt="" loading="lazy" />{/if}</span>
                <span class="nm"><bdi>{clean(e.name)}</bdi></span>
                <span class="sub"><bdi>{clean(e.owner?.displayName) || 'Unknown'}</bdi></span>
                <span class="adm-flags"><time class="adm-num" datetime={e.createdAt}>{date(e.createdAt)}</time></span>
              </a>
            </li>
          {/each}
        </ul>
        </div>
      {:else if review && nextReview === null}
        <ul class="adm-sheet tiles" aria-hidden="true">{#each { length: NEXT } as _, i (i)}<li class="adm-cell tile"><span class="ph-tile ui-skeleton"></span></li>{/each}</ul>
      {/if}
      {#if reports && reported?.length}
        <div class="next">
        <h3 class="adm-label" id="ov-next-reports">Next reports</h3>
        <ul class="adm-sheet tiles" aria-labelledby="ov-next-reports">
          {#each reported as g (g.emote.id)}
            <li>
              <a class="adm-cell tile" href="/admin/reports?emote={encodeURIComponent(g.emote.id)}">
                <span class="pic">{#if ready(g.emote)}{@const t = thumb(g.emote)}<img src={t.pic.src} srcset={t.pic.srcset} sizes={t.pic.srcset ? `${t.w}px` : undefined} width={t.d.width} height={t.d.height} alt="" loading="lazy" />{/if}</span>
                <span class="nm"><bdi>{clean(g.emote.name)}</bdi></span>
                <span class="sub"><bdi>{clean(g.reason)}</bdi></span>
                <span class="adm-flags"><span class="warn"><span class="adm-num">{count(g.n)}</span> {g.n === 1 ? 'report' : 'reports'}</span></span>
              </a>
            </li>
          {/each}
        </ul>
        </div>
      {/if}
    </section>
  {/if}

  {#if auditOk}
    <section class="adm-flat" aria-labelledby="ov-audit">
      <header><h2 class="adm-label" id="ov-audit">Recent staff activity</h2><a class="more" href="/admin/audit">Audit log<Icon name="chevron-right" size={14} /></a></header>
      {#if recent === null}
        <p class="none" aria-busy="true">Loading…</p>
      {:else if !recent.length}
        <p class="none">No activity yet.</p>
      {:else}
        <ol class="log">
          {#each recent as r (r.id)}
            <li>
              <time class="adm-num" datetime={r.createdAt} title={dateTime(r.createdAt)}>{date(r.createdAt) === date(new Date().toISOString()) ? clock(r.createdAt) : date(r.createdAt)}</time>
              <span class="who"><AccountLink id={r.actorId} /></span>
              <span class="what">{actionText(r.action)}</span>
              <span class="tgt adm-num">{r.targetKind.toLowerCase()} {r.targetId}</span>
            </li>
          {/each}
        </ol>
      {/if}
    </section>
  {/if}

  {#if maintenance}
    <details class="adm-flat maint">
      <summary><Icon name="chevron-right" size={14} /><span class="adm-label">Maintenance</span></summary>
      <div class="run">
        <p class="none">Remove stored AVIF stills that are larger than their WebP. Runs in the background.</p>
        <Confirm small label="Start clean-up" confirm="Click again to start" busy={cleaning} onconfirm={startCleanup} />
      </div>
    </details>
  {/if}
</div>

<style>
  h1, h2, p { margin: 0; }
  .next { display: grid; gap: 8px; min-width: 0; }
  .head { display: flex; flex-wrap: wrap; align-items: baseline; gap: 4px 12px; min-height: 40px; margin-bottom: 8px; }
  h1 { font-size: var(--t-page); font-weight: 600; line-height: 1.25; letter-spacing: -.02em; }

  .ov { display: grid; gap: 24px; min-width: 0; }
  .head { margin-bottom: -12px; }
  .needs { display: grid; gap: 12px; min-width: 0; }
  /* The strip: one bordered row of figures, each a link; they wrap to two a row on a phone. */
  .strip { display: grid; grid-template-columns: repeat(auto-fit, minmax(130px, 1fr)); gap: 1px; margin: 0; padding: 0; list-style: none;
    border: 1px solid var(--border); border-radius: var(--radius); background: var(--border); overflow: hidden; }
  .fig { display: grid; gap: 2px; align-content: start; height: 100%; padding: 12px 14px; color: var(--text); text-decoration: none; transition: background-color var(--fast); }
  .strip li { min-width: 0; background: var(--bg); }
  .fig .adm-label { display: flex; align-items: center; gap: 6px; }
  .fig .adm-label :global(svg) { color: var(--dim); }
  .num { display: block; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-family: var(--font-mono); font-size: var(--t-page); font-weight: 600; line-height: 1.3;
    font-variant-numeric: tabular-nums; color: var(--muted); }
  .num.some { color: var(--accent-text); }
  .num.quiet { color: var(--text); }
  .ph { display: inline-block; width: 48px; height: .8em; border-radius: var(--radius); vertical-align: baseline; }
  .sub { font-size: var(--t-fine); color: var(--dim); }
  .fig:focus-visible { outline: 2px solid var(--focus-ring); outline-offset: -2px; }
  .fig:active { opacity: .7; transition: none; }

  .tiles { --cell: 136px; }
  .tile { height: 128px; }
  .tile .pic { height: 52px; margin-bottom: 4px; }
  .tile .pic img { max-height: 44px; }
  .ph-tile { display: block; height: 100%; border-radius: var(--radius); }
  .none { font-size: var(--t-small); color: var(--muted); }
  /* A closed disclosure: the one-off tools stay out of the way until asked for. */
  .maint summary { display: flex; align-items: center; gap: 6px; min-height: 24px; cursor: pointer; list-style: none; }
  .maint summary::-webkit-details-marker { display: none; }
  .maint summary :global(svg) { color: var(--dim); transition: rotate var(--fast, .15s); }
  .maint[open] summary :global(svg) { rotate: 90deg; }
  .maint summary:focus-visible { outline: 2px solid var(--focus-ring); outline-offset: 2px; }
  .run { display: flex; flex-wrap: wrap; align-items: center; gap: 8px 16px; padding-top: 8px; }
  .run p { flex: 1 1 260px; min-width: 0; }

  .adm-flat > header { justify-content: space-between; }
  .more { display: inline-flex; align-items: center; gap: 4px; font-size: var(--t-small); font-weight: 600; color: var(--muted); text-decoration: none; }
  .log { list-style: none; margin: 0; padding: 0; border-top: 1px solid var(--border); }
  .log li { display: grid; grid-template-columns: 84px minmax(90px, 160px) minmax(0, 1fr) minmax(0, 220px); align-items: center; gap: 12px; min-height: 40px;
    border-bottom: 1px solid var(--border); font-size: var(--t-small); }
  .log time { font-size: var(--t-fine); color: var(--dim); }
  .who, .what, .tgt { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .who { font-weight: 600; }
  .tgt { font-size: 12px; color: var(--dim); text-align: right; }
  @media (max-width: 719.98px) {
    .log li { grid-template-columns: 84px minmax(0, 1fr); padding: 6px 0; }
    .what { grid-column: 2; }
    .tgt { display: none; }
  }

  .more:focus-visible { outline: 2px solid var(--focus-ring); outline-offset: 2px; }
  @media (prefers-reduced-motion: reduce) { .maint summary :global(svg) { transition: none; } }
  @media (hover: hover) {
    .more:hover { color: var(--text); text-decoration: underline; text-underline-offset: 3px; }
    .fig:hover { background: var(--row-hover); }
  }
</style>
