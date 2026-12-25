<script lang="ts">
  // Statistics (stats.view, ADR 0072): how cyex.tv grows. One range switch scopes everything
  // (7, 30, 90, 365 days or all, kept in `?days=`); a row of headline figures, each with its change
  // against the same number of days before; charts over days (weeks past 120 days, months past
  // about two years); then breakdowns: connections per platform, the emotes in the most channels
  // and the ones channels added most. Money only with shop.orders or stats.money as well. Every panel holds its
  // size while it loads, keeps its last picture (faded) while a new range loads, and says its own
  // error. Emote numbers are about sets and channels, never chat use, which cyex.tv doesn't count.
  import { page } from '$app/state';
  import { gql } from '$lib/api';
  import { count } from '$lib/format';
  import { SITE_INSIGHTS, SITE_MONEY_STATS, SITE_STATS } from '$lib/queries';
  import type { SiteInsightsQuery, SiteMoneyStatsQuery, SiteStatsQuery } from '$lib/gql/graphql';
  import Bar from '$lib/admin/ui/Bar.svelte';
  import PanelState from '$lib/admin/ui/PanelState.svelte';
  import { pickInUrl } from '$lib/admin/ui/pick';
  import StatChart from '$lib/admin/StatChart.svelte';
  import StatInsights from '$lib/admin/StatInsights.svelte';
  import {
    RANGES, average, bucketSize, change, changeText, dayText, last, money, parseRange, percentText, ratio, sum, type RangeValue,
  } from '$lib/admin/stats';
  import EmotePicture from '$lib/components/EmotePicture.svelte';
  import Segmented from '$lib/components/Segmented.svelte';
  import Gate from '$lib/shop/Gate.svelte';
  import { loader } from '$lib/tool/loader.svelte';
  import { canAny } from '$lib/tool/can-any';

  type Site = SiteStatsQuery['siteStats'];
  type Day = Site['days'][number];
  type Money = SiteMoneyStatsQuery['siteMoneyStats'];

  const range = $derived(parseRange(page.url.searchParams.get('days')));
  const seesMoney = canAny('shop.orders', 'stats.money');

  const S = loader(async ({ fetch }) => (await gql(SITE_STATS, { days: Number(range) }, fetch)).siteStats);
  const M = loader(async ({ fetch }) => (seesMoney ? (await gql(SITE_MONEY_STATS, { days: Number(range) }, fetch)).siteMoneyStats : null));

  const I = loader(async ({ fetch }) => (await gql(SITE_INSIGHTS, { days: Number(range) }, fetch)).siteInsights);
  const insights = $derived<SiteInsightsQuery['siteInsights'] | null>(I.data);

  const site = $derived<Site | null>(S.data);
  // A new range is loading while the old one shows: faded, never blank.
  const stale = $derived(!!site && (S.loading || String(site.rangeDays) !== range));
  const days = $derived(site?.days ?? []);
  const before = $derived(site?.previousDays ?? []);
  const size = $derived(bucketSize(days.length));
  const versus = $derived(range === '0' ? '' : `vs previous ${range} days`);
  const counting = $derived(site?.activeSince ?? site?.visitorsSince ?? null);

  type Tile = { label: string; value: number | null; was: number | null; note?: string; total?: boolean };
  const tiles = $derived.by<Tile[]>(() => {
    if (!site) return [];
    const has = before.length > 0;
    const avg = (rows: Day[], key: 'activeAccounts' | 'visitors', since: string | null | undefined) => average(rows, key, since);
    return [
      { label: 'Users', value: last(days, 'accountsTotal'), was: has ? last(before, 'accountsTotal') : null, total: true },
      { label: 'New users', value: sum(days, 'accountsNew'), was: has ? sum(before, 'accountsNew') : null },
      { label: 'Signed in per day', value: avg(days, 'activeAccounts', site.activeSince), was: has ? avg(before, 'activeAccounts', site.activeSince) : null, note: 'average' },
      { label: 'Visitors per day', value: avg(days, 'visitors', site.visitorsSince), was: has ? avg(before, 'visitors', site.visitorsSince) : null, note: 'average' },
      { label: 'Emotes uploaded', value: sum(days, 'emotesUploaded'), was: has ? sum(before, 'emotesUploaded') : null },
      { label: 'Live emotes', value: last(days, 'emotesLive'), was: has ? last(before, 'emotesLive') : null, total: true },
      { label: 'Slots in sets', value: last(days, 'slotsTotal'), was: has ? last(before, 'slotsTotal') : null, total: true },
      { label: 'Channels linked', value: last(days, 'channelsTotal'), was: has ? last(before, 'channelsTotal') : null, total: true },
    ];
  });

  const platforms = $derived.by(() => {
    const d = days.at(-1);
    if (!d) return [];
    const list = [
      { label: 'Twitch', n: d.identitiesTwitch, color: 1 },
      { label: 'Kick', n: d.identitiesKick, color: 2 },
      { label: 'Discord', n: d.identitiesDiscord, color: 3 },
    ];
    const total = list.reduce((a, p) => a + p.n, 0);
    return list.map((p) => ({ ...p, share: total ? p.n / total : 0 }));
  });
  const linked = $derived({ twitch: sum(days, 'linksTwitch'), kick: sum(days, 'linksKick'), discord: sum(days, 'linksDiscord') });

  // Money: what was taken per currency, largest first, and the main currency's days for the chart.
  const moneyData = $derived<Money | null>(M.data);
  const moneyStale = $derived(!!moneyData && (M.loading || String(moneyData.rangeDays) !== range));
  function totals(list: Money['days']) {
    const by = new Map<string, number>();
    for (const d of list) for (const a of d.revenue) by.set(a.currency, (by.get(a.currency) ?? 0) + a.cents);
    return [...by.entries()].sort((a, b) => b[1] - a[1]);
  }
  const revenue = $derived(moneyData ? totals(moneyData.days) : []);
  const revenueBefore = $derived(new Map(moneyData ? totals(moneyData.previousDays) : []));
  const main = $derived(revenue[0]?.[0] ?? 'EUR');
  const moneyRows = $derived(
    (moneyData?.days ?? []).map((d) => ({
      day: d.day,
      orders: d.orders,
      subscriptionPayments: d.subscriptionPayments,
      paid: (d.revenue.find((a) => a.currency === main)?.cents ?? 0) / 100,
    })),
  );
  const moneySum = (list: Money['days'] | undefined, key: 'orders' | 'subscriptionPayments') => (list ?? []).reduce((a, d) => a + d[key], 0);

  // Subscriptions sit with the money (the same two permissions): the stock counts from the first
  // day it was kept, flows from the start. A day with no subscriber count says nothing yet.
  type SubKey = 'subsNew' | 'subsRenewed' | 'subsEnded' | 'trialsStarted' | 'trialsConverted' | 'gifts';
  // Plain numbers per day (the chart rows can't hold the revenue lists).
  const subRows = (list: Money['days'] | undefined) =>
    (list ?? []).map((d) => ({
      day: d.day, subscribers: d.subscribers, subsNew: d.subsNew, subsRenewed: d.subsRenewed, subsEnded: d.subsEnded,
      trialsStarted: d.trialsStarted, trialsConverted: d.trialsConverted, gifts: d.gifts,
    }));
  const subAll = $derived(subRows(moneyData?.days));
  const subSince = $derived(subAll.find((d) => d.subscribers > 0)?.day ?? null);
  const subDays = $derived(subSince ? subAll.filter((d) => d.day >= subSince) : []);
  const subBefore = $derived(subRows(moneyData?.previousDays));
  const subTiles = $derived.by(() => {
    if (!moneyData || !subDays.length) return [];
    const has = subBefore.length > 0 && !!subSince && subBefore.every((d) => d.day >= subSince);
    const flow = (label: string, key: SubKey) => ({ label, text: count(sum(subDays, key)), value: sum(subDays, key), was: has ? sum(subBefore, key) : null });
    const converted = (list: typeof subDays) => ratio(sum(list, 'trialsConverted'), sum(list, 'trialsStarted'));
    return [
      { label: 'Subscribers', text: count(last(subDays, 'subscribers')), value: last(subDays, 'subscribers'), was: has ? last(subBefore, 'subscribers') : null },
      flow('New subscriptions', 'subsNew'),
      flow('Renewals', 'subsRenewed'),
      flow('Ended', 'subsEnded'),
      flow('Trials started', 'trialsStarted'),
      { label: 'Trials paid', text: percentText(converted(subDays)), value: converted(subDays), was: has ? converted(subBefore) : null },
      flow('Gifts bought', 'gifts'),
    ];
  });

  // Review decisions for the approval rate in the review section.
  const decisions = $derived({
    now: [sum(days, 'emotesApproved'), sum(days, 'emotesRejected')] as [number, number],
    was: before.length ? ([sum(before, 'emotesApproved'), sum(before, 'emotesRejected')] as [number, number]) : null,
  });

  const fmt = (v: number | null, note?: string) => (v === null ? '–' : note === 'average' ? count(Math.round(v)) : count(v));
  function delta(t: { value: number | null; was: number | null }) {
    const pct = change(t.value, t.was);
    return pct === null ? null : { text: changeText(pct), up: Math.round(pct) > 0, down: Math.round(pct) < 0 };
  }
  const pick = (v: RangeValue) => pickInUrl('days', v === '30' ? null : v);
  const updated = $derived.by(() => {
    if (!site?.updatedAt) return 'Not counted yet';
    const mins = Math.max(0, Math.round((Date.now() - new Date(site.updatedAt).getTime()) / 60_000));
    return mins < 1 ? 'Counted just now' : mins < 60 ? `Counted ${count(mins)} min ago` : `Counted ${count(Math.round(mins / 60))} h ago`;
  });
</script>

<svelte:head><title>Statistics - Admin - cyex.tv</title></svelte:head>

<Gate permission="stats.view">
  <Bar title="Statistics" count={site ? `${dayText(site.from)} to ${dayText(site.to)}` : null}>
    {#snippet tools()}
      <div class="tools">
        <Segmented label="Range" size="s" options={RANGES.map((r) => ({ value: r.value, label: r.label }))} value={range} onchange={pick} />
        <span class="when">{site ? updated : ''}</span>
      </div>
    {/snippet}
  </Bar>

  <div class="stats" aria-busy={S.loading}>
    <!-- Headline figures: the value, and its change against the days before. -->
    <section aria-labelledby="st-head" class:stale>
      <h2 class="sr-only" id="st-head">Headline figures</h2>
      {#if site}
        <dl class="tiles">
          {#each tiles as t (t.label)}
            {@const d = delta(t)}
            <div>
              <dt>{t.label}</dt>
              <dd class="v">{fmt(t.value, t.note)}</dd>
              <dd class="d">
                {#if d}<span class:up={d.up} class:down={d.down}>{d.text}</span> {versus}{:else if t.value === null}Not counted yet{:else if range === '0'}{t.note === 'average' ? 'Average of every counted day' : t.total ? 'Now' : 'Since the start'}{:else}Nothing to compare with{/if}
              </dd>
            </div>
          {/each}
        </dl>
      {:else}
        <div class="tiles-hold"><PanelState problem={S.error} what="statistics" onretry={S.reload} /></div>
      {/if}
    </section>

    {#snippet panel(title: string, hint: string, body: import('svelte').Snippet)}
      <section class="panel" class:stale aria-label={title}>
        <header><h2 class="adm-label">{title}</h2><span class="hint">{hint}</span></header>
        {#if site}{@render body()}{:else}<div class="hold"><PanelState problem={S.error} what={title.toLowerCase()} onretry={S.reload} /></div>{/if}
      </section>
    {/snippet}

    <div class="charts">
      {#snippet users()}<StatChart label="Users" rows={days} {size} series={[{ key: 'accountsTotal', label: 'Users', how: 'last', color: 1 }]} />{/snippet}
      {@render panel('Users', 'Accounts at the end of each day', users)}

      {#snippet links()}
        <StatChart label="Connections linked" rows={days} {size} kind="columns" series={[
          { key: 'linksTwitch', label: 'Twitch', how: 'sum', color: 1 },
          { key: 'linksKick', label: 'Kick', how: 'sum', color: 2 },
          { key: 'linksDiscord', label: 'Discord', how: 'sum', color: 3 },
        ]} />
      {/snippet}
      {@render panel('Connections linked', 'A new account links its first one', links)}

      {#snippet people()}
        {#if counting}
          <StatChart label="Visitors and signed-in users per day" rows={days} {size} since={counting} series={[
            { key: 'visitors', label: 'Visitors', how: 'mean', color: 1 },
            { key: 'activeAccounts', label: 'Signed in', how: 'mean', color: 2 },
          ]} />
        {:else}
          <p class="none">Nothing counted yet. Visitors and signed-in users are counted from the first count on; there is no history before it.</p>
        {/if}
      {/snippet}
      {@render panel('Visitors and signed-in users', counting ? `Per day, counted since ${dayText(counting)}${size === 'day' ? '' : '; averaged'}` : 'Per day', people)}

      {#snippet emotes()}
        <StatChart label="Emotes per day" rows={days} {size} series={[
          { key: 'emotesUploaded', label: 'Uploaded', how: 'sum', color: 1 },
          { key: 'emotesApproved', label: 'Approved', how: 'sum', color: 3 },
          { key: 'emotesRejected', label: 'Rejected', how: 'sum', color: 2 },
        ]} />
      {/snippet}
      {@render panel('Emotes', 'Uploads and review decisions', emotes)}

      {#snippet live()}<StatChart label="Live emotes" rows={days} {size} series={[{ key: 'emotesLive', label: 'Live emotes', how: 'last', color: 1 }]} />{/snippet}
      {@render panel('Live emotes', 'Approved and not deleted', live)}

      {#snippet setMoves()}
        <StatChart label="Emotes put in and taken out of sets" rows={days} {size} series={[
          { key: 'setAdds', label: 'Added', how: 'sum', color: 1 },
          { key: 'setRemoves', label: 'Removed', how: 'sum', color: 2 },
        ]} />
      {/snippet}
      {@render panel('Emotes in sets', 'Put in and taken out of any set', setMoves)}

      {#snippet channelMoves()}
        <StatChart label="Channels adding and removing emotes" rows={days} {size} series={[
          { key: 'channelAdds', label: 'Added', how: 'sum', color: 1 },
          { key: 'channelRemoves', label: 'Removed', how: 'sum', color: 2 },
        ]} />
      {/snippet}
      {@render panel('Emotes in channels', 'Channels that added or removed an emote', channelMoves)}

      {#snippet slots()}<StatChart label="Emote slots in sets" rows={days} {size} series={[{ key: 'slotsTotal', label: 'Slots', how: 'last', color: 1 }]} />{/snippet}
      {@render panel('Emote slots in sets', 'Across every set', slots)}

      {#snippet made()}
        <StatChart label="Channels and sets made" rows={days} {size} series={[
          { key: 'setsNew', label: 'Sets', how: 'sum', color: 1 },
          { key: 'channelsNew', label: 'Channels', how: 'sum', color: 2 },
        ]} />
      {/snippet}
      {@render panel('Channels and sets', 'Made per day', made)}

      {#snippet reports()}<StatChart label="Reports opened" rows={days} {size} kind="columns" series={[{ key: 'reportsNew', label: 'Reports', how: 'sum', color: 1 }]} />{/snippet}
      {@render panel('Reports opened', 'Emote and picture reports', reports)}
    </div>

    <div class="breakdowns">
      <section class="panel" class:stale aria-labelledby="st-plat">
        <header><h2 class="adm-label" id="st-plat">Connections</h2><span class="hint">Logins per platform now, + linked in this range</span></header>
        {#if !site}
          <div class="hold-s"><PanelState problem={S.error} what="connections" onretry={S.reload} /></div>
        {:else if !platforms.some((p) => p.n)}
          <p class="none">No connections yet.</p>
        {:else}
          <div class="split" aria-hidden="true">
            {#each platforms as p (p.label)}{#if p.n}<span class="c{p.color}" style:flex-grow={p.n}></span>{/if}{/each}
          </div>
          <ul class="rows">
            {#each platforms as p (p.label)}
              <li>
                <span class="sw c{p.color}" aria-hidden="true"></span>
                <span class="name">{p.label}</span>
                <span class="num">{count(p.n)}</span>
                <span class="num dim">{Math.round(p.share * 100)}%</span>
                <span class="num dim" title="Linked in this range">+{count(p.label === 'Twitch' ? linked.twitch : p.label === 'Kick' ? linked.kick : linked.discord)}</span>
              </li>
            {/each}
          </ul>
        {/if}
      </section>

      <section class="panel top" class:stale aria-labelledby="st-top">
        <header><h2 class="adm-label" id="st-top">In the most channels</h2><span class="hint">In sets and channels now, not chat use</span></header>
        {#if !site}
          <div class="hold-l"><PanelState problem={S.error} what="emotes" onretry={S.reload} /></div>
        {:else if !site.topEmotes.length}
          <p class="none">No emote is in a channel yet.</p>
        {:else}
          <ol class="emotes">
            <li class="head" aria-hidden="true"><span></span><span>Emote</span><span class="num">Channels</span><span class="num">Sets</span></li>
            {#each site.topEmotes.slice(0, 10) as t, i (t.emote.id)}
              <li>
                <span class="rank">{i + 1}</span>
                <a class="em" href="/emotes/{t.emote.id}"><EmotePicture emote={t.emote} shown={24} /><bdi>{t.emote.name}</bdi></a>
                <span class="num">{count(t.channels)}<span class="sr-only"> channels</span></span>
                <span class="num dim">{count(t.sets)}<span class="sr-only"> sets</span></span>
              </li>
            {/each}
          </ol>
        {/if}
      </section>

      <section class="panel" class:stale aria-labelledby="st-added">
        <header><h2 class="adm-label" id="st-added">Most added to channels</h2><span class="hint">{range === '0' ? 'Since counting began' : `In the last ${range} days`}</span></header>
        {#if !site}
          <div class="hold-l"><PanelState problem={S.error} what="emotes" onretry={S.reload} /></div>
        {:else if !site.mostAdded.length}
          <p class="none">No channel added an emote in this range.</p>
        {:else}
          <ol class="emotes">
            <li class="head" aria-hidden="true"><span></span><span>Emote</span><span class="num">Added</span><span class="num">Removed</span></li>
            {#each site.mostAdded as t, i (t.emote.id)}
              <li>
                <span class="rank">{i + 1}</span>
                <a class="em" href="/emotes/{t.emote.id}"><EmotePicture emote={t.emote} shown={24} /><bdi>{t.emote.name}</bdi></a>
                <span class="num">{count(t.channelsAdded)}<span class="sr-only"> channels added it</span></span>
                <span class="num dim">{count(t.channelsRemoved)}<span class="sr-only"> removed it</span></span>
              </li>
            {/each}
          </ol>
        {/if}
      </section>
    </div>

    <StatInsights data={insights} loading={I.loading} problem={I.error} reload={I.reload} {range} {size} {versus} {decisions} />

    {#if seesMoney}
      <section class="panel money" class:stale={moneyStale} aria-labelledby="st-money">
        <header><h2 class="adm-label" id="st-money">Money</h2><span class="hint">Shop orders and subscription payments, as taken, tax included</span></header>
        {#if !moneyData}
          <div class="hold"><PanelState problem={M.error} what="money" onretry={M.reload} /></div>
        {:else}
          <dl class="tiles">
            {#each revenue.length ? revenue : [[main, 0] as [string, number]] as [cur, cents] (cur)}
              {@const was = moneyData.previousDays.length ? (revenueBefore.get(cur) ?? 0) : null}
              {@const d = delta({ value: cents, was })}
              <div><dt>Paid in {cur}</dt><dd class="v">{money(cents, cur)}</dd><dd class="d">{#if d}<span class:up={d.up} class:down={d.down}>{d.text}</span> {versus}{:else}{range === '0' ? 'Since the start' : 'Nothing to compare with'}{/if}</dd></div>
            {/each}
            {#each [{ label: 'Shop orders', key: 'orders' as const }, { label: 'Subscription payments', key: 'subscriptionPayments' as const }] as m (m.key)}
              {@const d = delta({ value: moneySum(moneyData.days, m.key), was: moneyData.previousDays.length ? moneySum(moneyData.previousDays, m.key) : null })}
              <div><dt>{m.label}</dt><dd class="v">{count(moneySum(moneyData.days, m.key))}</dd><dd class="d">{#if d}<span class:up={d.up} class:down={d.down}>{d.text}</span> {versus}{:else}{range === '0' ? 'Since the start' : 'Nothing to compare with'}{/if}</dd></div>
            {/each}
          </dl>
          {#if subTiles.length}
            <h3 class="sub-title">Subscriptions</h3>
            <dl class="tiles">
              {#each subTiles as t (t.label)}
                {@const d = delta(t)}
                <div><dt>{t.label}</dt><dd class="v">{t.text}</dd><dd class="d">{#if d}<span class:up={d.up} class:down={d.down}>{d.text}</span> {versus}{:else}{range === '0' ? 'Since the start' : 'Nothing to compare with'}{/if}</dd></div>
              {/each}
            </dl>
            <div class="charts">
              <StatChart label="Subscribers" rows={subDays} {size} series={[{ key: 'subscribers', label: 'Subscribers', how: 'last', color: 1 }]} />
              <StatChart label="Subscription changes per day" rows={subDays} {size} series={[
                { key: 'subsNew', label: 'New', how: 'sum', color: 1 },
                { key: 'subsRenewed', label: 'Renewed', how: 'sum', color: 3 },
                { key: 'subsEnded', label: 'Ended', how: 'sum', color: 2 },
              ]} />
              <StatChart label="Trials and gifts per day" rows={subDays} {size} series={[
                { key: 'trialsStarted', label: 'Trials started', how: 'sum', color: 1 },
                { key: 'trialsConverted', label: 'Trials paid', how: 'sum', color: 3 },
                { key: 'gifts', label: 'Gifts bought', how: 'sum', color: 2 },
              ]} />
            </div>
            <p class="ui-hint">Counted from {dayText(subSince ?? '')}. Ended: access ran out with no period after it. Trials paid: first payment of a free trial. Renewals are payments after the first.</p>
          {/if}
          <StatChart label="Paid per day in {main}" rows={moneyRows} size={bucketSize(moneyRows.length)} kind="columns"
            format={(n) => money(n * 100, main)} series={[{ key: 'paid', label: `Paid (${main})`, how: 'sum', color: 1 }]} />
        {/if}
      </section>
    {/if}

    <p class="ui-hint foot">Days run midnight to midnight, Berlin time. Counts are recounted every few minutes, totals about hourly. Totals before the first count are what still exists, by the day it was made. Visitors are counted anonymously: no cookies, only daily totals are kept.</p>
  </div>
</Gate>

<style>
  .tools { display: flex; flex-wrap: wrap; align-items: center; gap: 8px 16px; flex: 1 1 auto; min-width: 0; max-width: 100%; }
  .when { font-size: var(--t-fine); color: var(--dim); min-width: 10ch; }
  .stats { display: grid; gap: 28px; }
  .stale { opacity: .55; transition: opacity var(--base); }

  .tiles { container-type: inline-size; margin: 0; display: grid; grid-template-columns: repeat(auto-fill, minmax(max(150px, calc(25% - 1px)), 1fr)); border-top: 1px solid var(--border); border-left: 1px solid var(--border); }
  .tiles > div { display: grid; gap: 4px; align-content: start; min-width: 0; padding: 12px 14px; border-right: 1px solid var(--border); border-bottom: 1px solid var(--border); }
  .tiles dt { font-size: var(--t-label); font-weight: 600; letter-spacing: .06em; text-transform: uppercase; color: var(--dim); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .tiles .v { margin: 0; font-family: var(--font-mono); font-size: clamp(16px, 5.4cqi, 22px); font-weight: 600; line-height: 1.15; font-variant-numeric: tabular-nums; color: var(--text); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .tiles .d { margin: 0; min-height: 18px; font-size: var(--t-fine); color: var(--muted); }
  .tiles .d span { font-family: var(--font-mono); font-weight: 600; font-variant-numeric: tabular-nums; color: var(--text); }
  .tiles .d .up { color: var(--green); }
  .tiles .d .down { color: var(--red); }
  /* The tiles' height while they load: two rows of four. */
  .tiles-hold { min-height: 190px; border-top: 1px solid var(--border); }

  .charts { display: grid; grid-template-columns: repeat(auto-fill, minmax(min(100%, 420px), 1fr)); gap: 28px 28px; }
  .breakdowns { display: grid; grid-template-columns: repeat(auto-fill, minmax(min(100%, 340px), 1fr)); gap: 28px; align-items: start; }
  /* The long top-emotes list takes two rows, so the short lists beside it stack instead of leaving a gap. */
  .breakdowns > .top { grid-row: span 2; }
  .panel { min-width: 0; border-top: 1px solid var(--border); }
  .panel header { display: flex; flex-wrap: wrap; align-items: baseline; gap: 2px 10px; min-height: 40px; padding: 10px 0 6px; }
  .panel header .hint { font-size: var(--t-fine); color: var(--dim); }
  /* A chart's room (legend, plot, table line) while it loads or fails, so nothing moves when it arrives. */
  .hold { min-height: 232px; }
  .hold-s { min-height: 150px; }
  .hold-l { min-height: 300px; }
  .none { margin: 0; padding: 8px 0 16px; font-size: var(--t-small); color: var(--muted); }

  .split { display: flex; gap: 2px; height: 8px; margin: 6px 0 10px; }
  .split span { flex: 1 1 0; min-width: 2px; border-radius: var(--radius-pill); background: var(--c); }
  .c1 { --c: #338ced; }
  .c2 { --c: #e76624; }
  .c3 { --c: #00a888; }
  :global([data-theme='light']) .c1 { --c: #257de0; }
  :global([data-theme='light']) .c2 { --c: #f47230; }
  :global([data-theme='light']) .c3 { --c: #00b894; }
  .rows { list-style: none; margin: 0; padding: 0; }
  .rows li { display: grid; grid-template-columns: 12px minmax(0, 1fr) auto 3.5rem 4.5rem; align-items: center; gap: 10px; min-height: 40px; border-bottom: 1px solid var(--border); font-size: var(--t-small); }
  .sw { width: 10px; height: 10px; border-radius: var(--radius-sm); background: var(--c); }

  .emotes { list-style: none; margin: 0; padding: 0; }
  .emotes li { display: grid; grid-template-columns: 1.75rem minmax(0, 1fr) 5rem 4rem; align-items: center; gap: 10px; min-height: 40px; border-bottom: 1px solid var(--border); font-size: var(--t-small); }
  .emotes .head { min-height: 28px; font-size: var(--t-label); font-weight: 600; letter-spacing: .06em; text-transform: uppercase; color: var(--dim); }
  .rank { font-family: var(--font-mono); font-size: var(--t-fine); color: var(--dim); font-variant-numeric: tabular-nums; text-align: right; }
  .em { display: flex; align-items: center; gap: 10px; min-width: 0; min-height: 36px; color: var(--text); text-decoration: none; border-radius: var(--radius); }
  .em :global(img) { flex: none; width: 40px; height: 24px; object-fit: contain; }
  .em bdi { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .em:focus-visible { outline: 2px solid var(--focus-ring); outline-offset: 2px; }
  .num { font-family: var(--font-mono); font-variant-numeric: tabular-nums; text-align: right; color: var(--text); }
  .num.dim { color: var(--muted); }
  @media (hover: hover) { .em:hover bdi { text-decoration: underline; text-underline-offset: 3px; } }

  .money { display: grid; gap: 16px; padding-bottom: 8px; }
  .foot { margin: 0; max-width: 760px; }
  .sub-title { margin: 8px 0 0; font-size: var(--t-label); font-weight: 600; letter-spacing: .06em; text-transform: uppercase; color: var(--dim); }
  :global(html[data-input='touch']) .emotes li, :global(html[data-input='touch']) .rows li { min-height: 48px; }
  @media (prefers-reduced-motion: reduce) { :global(html:not([data-motion='full'])) .stale { transition: none; } }
</style>
