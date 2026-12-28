<script lang="ts">
  // The admin frame and gate. The signed-in layout (../+layout.svelte) signs you in and hands
  // staff (and anyone before the account is known) to this layout, which draws the admin rail (the
  // sections your permissions open, lib/admin/shell/sections, with the open tickets and shop
  // counts) and keeps AdminShell and its styles out of every /me page. Signed in without admin
  // permissions it shows the no-access state in the plain frame the signed-in layout draws.
  import { quiet } from '$lib/quiet';
  import { page } from '$app/state';
  import { gql } from '$lib/api';
  import type { AdminCountsQuery } from '$lib/gql/graphql';
  import { ADMIN_COUNTS } from '$lib/queries';
  import { adminCountVars, asksForCounts, reviewWaiting } from '$lib/admin/review-count';
  import { cutByLimit } from '$lib/admin/paste-limit';
  import AdminShell from '$lib/admin/shell/AdminShell.svelte';
  import { provideAdminCounts } from '$lib/admin/shell/counts';
  import { adminRail as adminRailFor } from '$lib/admin/shell/sections';
  import PageTitle from '$lib/components/PageTitle.svelte';
  import State from '$lib/components/State.svelte';
  import ToolSkeleton from '$lib/tool/ToolSkeleton.svelte';
  import type { RailGroup } from '$lib/shell/rail';
  import { count } from '$lib/format';
  import { loadShopCounts, shopCounts } from '$lib/shop/counts.svelte';
  import { loadSeasonalCounts, seasonal } from '$lib/admin/seasonal/counts.svelte';
  import { waiting as seasonalWaiting } from '$lib/admin/seasonal/links';
  import { notify } from '$lib/tool/notices.svelte';
  import { can, isAdmin, session } from '$lib/tool/session.svelte';

  let { children } = $props();

  const COUNTS_REFRESH_MS = 60_000;

  const admin = $derived(isAdmin(session.me));

  // Open tickets for the admin rail's counts; the overview reads them from here too.
  let counts = $state<AdminCountsQuery | null>(null);
  let countsFailed = $state(false);
  function loadCounts() {
    if (!admin) return;
    const vars = adminCountVars(can);
    if (!asksForCounts(vars)) return;
    countsFailed = false;
    void quiet(gql(ADMIN_COUNTS, vars).then((r) => (counts = r)), 'admin counts', () => (countsFailed = true));
  }
  $effect(() => {
    void session.me; // permissions come from the account
    loadCounts();
  });
  provideAdminCounts({
    get data() {
      return counts;
    },
    get failed() {
      return countsFailed;
    },
    reload: reloadAll,
  });

  // Every number on the rail: the tickets, the shop rows and the seasonal queue. A page calls this
  // (through adminCounts().reload) after it completes an item, so the rail, the overview and the
  // headings are right at once, and it runs on its own every minute while the tab is visible and
  // when the tab comes back, so another staff member's work shows too.
  function reloadAll() {
    if (!admin) return;
    loadCounts();
    void loadShopCounts();
    void loadSeasonalCounts();
  }
  $effect(() => {
    if (!admin) return;
    loadShopCounts().catch(() => {});
    void loadSeasonalCounts();
  });
  $effect(() => {
    if (!admin) return;
    const tick = () => document.visibilityState === 'visible' && reloadAll();
    const timer = setInterval(tick, COUNTS_REFRESH_MS);
    document.addEventListener('visibilitychange', tick);
    return () => {
      clearInterval(timer);
      document.removeEventListener('visibilitychange', tick);
    };
  });

  // A field cuts a paste past its limit silently: say so when it happens, on any admin field.
  function onpaste(e: ClipboardEvent) {
    const t = e.target;
    if (!(t instanceof HTMLInputElement || t instanceof HTMLTextAreaElement)) return;
    const cut = cutByLimit(t, e.clipboardData?.getData('text') ?? '');
    if (cut) notify(`This field takes ${count(t.maxLength)} characters, so ${count(cut)} of what you pasted was left out.`, true);
  }

  const adminRail = $derived.by<RailGroup[]>(() => {
    void session.me; // permissions come from the account
    const c = { review: reviewWaiting(counts, can), seasonal: seasonalWaiting(seasonal.counts), reports: counts?.reportQueue?.total, screens: counts?.reportedOfflineScreens ?? undefined, bugs: counts?.bugReportCounts ? counts.bugReportCounts.open + counts.bugReportCounts.inProgress : undefined, items: shopCounts.items, orders: shopCounts.orders, codes: shopCounts.codes };
    return adminRailFor(can, c, page.url.pathname);
  });
</script>

{#if admin || !session.me}
  <!-- Before the account is known the frame is already there (the path decides), and its rows fill in. -->
  <AdminShell groups={adminRail} loading={!session.me}>
    <div class="ui-page adm-page" class:pending={!session.me} onpastecapture={onpaste} role="presentation">
      {#if !session.me}
        <PageTitle title="Loading… - cyex.tv" />
        <ToolSkeleton />
      {:else}
        {@render children()}
      {/if}
    </div>
  </AdminShell>
{:else}
  <PageTitle title="No access - Admin - cyex.tv" />
  <State level={1} role="status" title="You don’t have access.">
    Your account doesn’t have moderation or admin permissions.
    {#snippet actions()}<a class="ui-btn secondary" href="/me">Back to your emotes</a>{/snippet}
  </State>
{/if}

<style>
  /* Its own block formatting context: the Split's pull-up margin stays inside, so the page's box
     doesn't move when the loading line gives way to the page. */
  .adm-page { display: flow-root; }
</style>
