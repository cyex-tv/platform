<script lang="ts">
  // The statistics page's second half (stats.view, ADR 0072 amended 2026/12/22): how new users
  // get on, what people search for and don't find, the review queue, developer use, the API's load,
  // Twitch against Kick, and the badges and paints in use. One read (`siteInsights`), one titled
  // section each, the same panels and charts as above. Everything here is counted from the first run
  // after it was added (hourly stocks, daily totals, and counters the API writes about once a
  // minute), so a chart only shows those days; the funnel has its history. Search texts are
  // anonymous: no account is kept with them.
  import { count } from '$lib/format';
  import type { SiteInsightsQuery } from '$lib/gql/graphql';
  import PanelState from '$lib/admin/ui/PanelState.svelte';
  import StatChart from '$lib/admin/StatChart.svelte';
  import {
    average, change, changeText, cohortRows, dayText, durationText, last, percentText, ratio, sum, type BucketSize,
  } from '$lib/admin/stats';

  type Insights = SiteInsightsQuery['siteInsights'];
  type Props = {
    data: Insights | null;
    loading: boolean;
    problem: string | boolean | null;
    reload: () => void;
    range: string;
    size: BucketSize;
    versus: string;
    /** Review decisions in the range and in the days before (approved, rejected), from `siteStats`. */
    decisions: { now: [number, number]; was: [number, number] | null };
  };
  let { data, loading, problem, reload, range, size, versus, decisions }: Props = $props();
  // The panels only render their bodies once the data is here.
  const ins = $derived(data as Insights);

  const stale = $derived(!!data && (loading || String(data.rangeDays) !== range));
  const since = $derived(data?.since ?? null);
  // Rows that were counted: before `since` these numbers don't exist.
  const kept = $derived(since ? (data?.days ?? []).filter((d) => d.day >= since) : []);
  const keptBefore = $derived.by(() => {
    const was = data?.previousDays ?? [];
    return since && was.length && was.every((d) => d.day >= since) ? was : [];
  });
  const funnel = $derived(data ? cohortRows(data.days, size, data.to, ins.returnsSince ?? null) : []);
  const shownFunnel = $derived(funnel.slice(-12));

  type Tile = { label: string; text: string; value: number | null; was: number | null; note?: string };
  function delta(t: { value: number | null; was: number | null }) {
    const pct = change(t.value, t.was);
    return pct === null ? null : { text: changeText(pct), up: Math.round(pct) > 0, down: Math.round(pct) < 0 };
  }
  // A tile built from the counted days and the same number of days before, when those were counted.
  function tile(label: string, text: (v: number) => string, now: number | null, was: number | null, note?: string): Tile {
    return { label, text: now === null ? '–' : text(now), value: now, was, note };
  }
  const n = (v: number) => count(Math.round(v));
  const nowOrNull = (rows: unknown[], f: () => number) => (rows.length ? f() : null);

  const reviewTiles = $derived.by<Tile[]>(() => {
    const has = keptBefore.length > 0;
    // Days nothing was reviewed on say nothing about how long it takes.
    const mean = (rows: typeof kept, key: 'reviewMedianMinutes' | 'reviewP90Minutes') => {
      const on = rows.filter((r) => r.reviewMedianMinutes > 0);
      return on.length ? sum(on, key) / on.length : null;
    };
    const approved = ([a, r]: [number, number]) => ratio(a, a + r);
    return [
      tile('Waiting for review', n, nowOrNull(kept, () => last(kept, 'queuePending')), has ? last(keptBefore, 'queuePending') : null, 'now'),
      tile('Median time to a verdict', durationText, mean(kept, 'reviewMedianMinutes'), has ? mean(keptBefore, 'reviewMedianMinutes') : null, 'average of days'),
      tile('Slowest tenth', durationText, mean(kept, 'reviewP90Minutes'), has ? mean(keptBefore, 'reviewP90Minutes') : null, 'average of days'),
      tile('Approval rate', percentText, approved(decisions.now), decisions.was ? approved(decisions.was) : null, 'of decisions'),
      tile('Failed uploads', n, nowOrNull(kept, () => sum(kept, 'uploadsFailed')), has ? sum(keptBefore, 'uploadsFailed') : null),
    ];
  });
  const loadTiles = $derived.by<Tile[]>(() => {
    const has = keptBefore.length > 0;
    const errors = (rows: typeof kept) => ratio(sum(rows, 'serverErrors'), sum(rows, 'requests'));
    const p95 = (rows: typeof kept) => average(rows.filter((r) => r.requests > 0), 'latencyP95Ms', since);
    return [
      tile('Requests per day', n, average(kept, 'requests', since), has ? average(keptBefore, 'requests', since) : null, 'average'),
      tile('Server errors', percentText, errors(kept), has ? errors(keptBefore) : null, 'of requests'),
      tile('Answer time, 95th percentile', (v) => `${n(v)} ms`, p95(kept), has ? p95(keptBefore) : null, 'average of days'),
      tile('Live connections, busiest day', n, nowOrNull(kept, () => Math.max(...kept.map((d) => d.wsPeak))), has ? Math.max(...keptBefore.map((d) => d.wsPeak)) : null, 'peak'),
    ];
  });
  const searchTiles = $derived.by<Tile[]>(() => {
    const has = keptBefore.length > 0;
    const miss = (rows: typeof kept) => ratio(sum(rows, 'searchesEmpty'), sum(rows, 'searches'));
    return [
      tile('Searches', n, nowOrNull(kept, () => sum(kept, 'searches')), has ? sum(keptBefore, 'searches') : null),
      tile('Found nothing', percentText, miss(kept), has ? miss(keptBefore) : null, 'of searches'),
    ];
  });

  // Platforms: the last counted day's stocks, and the channels made in the range.
  const platformRows = $derived.by(() => {
    if (!kept.length) return [];
    const d = kept[kept.length - 1];
    return [
      { label: 'Twitch', channels: d.channelsTwitch, active: d.activeChannelsTwitch, made: sum(kept, 'channelsNewTwitch') },
      { label: 'Kick', channels: d.channelsKick, active: d.activeChannelsKick, made: sum(kept, 'channelsNewKick') },
    ];
  });

  const fmtMs = (v: number) => `${count(Math.round(v))} ms`;
  const fmtMin = (v: number) => durationText(v);
  const none = 'Nothing counted yet. These numbers are counted from the first run after they were added; there is no history before it.';
</script>

{#snippet panel(title: string, hint: string, body: import('svelte').Snippet)}
  <section class="panel" class:stale aria-label={title}>
    <header><h2 class="adm-label">{title}</h2><span class="hint">{hint}</span></header>
    {#if data}{@render body()}{:else}<div class="hold"><PanelState {problem} what={title.toLowerCase()} onretry={reload} /></div>{/if}
  </section>
{/snippet}

{#snippet tiles(list: Tile[])}
  <dl class="tiles" class:stale>
    {#each list as t (t.label)}
      {@const d = delta(t)}
      <div>
        <dt>{t.label}</dt>
        <dd class="v">{t.text}</dd>
        <dd class="d">
          {#if d}<span class:up={d.up} class:down={d.down}>{d.text}</span> {versus}{:else if t.value === null}Not counted yet{:else if range === '0'}{t.note ?? 'Since the start'}{:else}{t.note ? `${t.note[0].toUpperCase()}${t.note.slice(1)}` : 'Nothing to compare with'}{/if}
        </dd>
      </div>
    {/each}
  </dl>
{/snippet}

<!-- Growth: the funnel of new users by signup week. -->
<section class="group" aria-labelledby="in-growth">
  <h2 class="group-title" id="in-growth">Growth</h2>
  <div class="wide">
    {#snippet funnelBody()}
      {#if !ins.days.some((d) => d.cohortSize)}
        <p class="none">No accounts were made in this range.</p>
      {:else}
        <div class="scroll">
          <table class="funnel">
            <caption class="sr-only">New-user funnel by signup {size === 'month' ? 'month' : 'week'}</caption>
            <thead>
              <tr><th scope="col">{size === 'month' ? 'Month' : 'Week'}</th><th scope="col">Signed up</th><th scope="col">Linked a channel</th><th scope="col">Added an emote</th><th scope="col">Back in 7 days</th><th scope="col">Back in 30 days</th></tr>
            </thead>
            <tbody>
              {#each [...shownFunnel].reverse() as r (r.label)}
                <tr>
                  <th scope="row">{r.label.replace('Week of ', '')}</th>
                  <td>{count(r.size)}</td>
                  <td>{percentText(ratio(r.linked, r.size))}</td>
                  <td>{percentText(ratio(r.emoted, r.size))}</td>
                  <td>{percentText(r.back7)}</td>
                  <td>{percentText(r.back30)}</td>
                </tr>
              {/each}
            </tbody>
          </table>
        </div>
        <p class="note">
          Shares of the accounts made that week. A return needs its whole window to be over: a week's 7-day return counts only the days at least 7 days old.
          {#if ins.returnsSince}Returns are noticed from {dayText(ins.returnsSince)} on; earlier accounts show a dash.{:else}Returns are not noticed yet.{/if}
          {#if funnel.length > shownFunnel.length}Latest {shownFunnel.length} of {funnel.length}.{/if}
        </p>
      {/if}
    {/snippet}
    {@render panel('New-user funnel', 'By the day the account was made', funnelBody)}
  </div>
</section>

<!-- Search. -->
<section class="group" aria-labelledby="in-search">
  <h2 class="group-title" id="in-search">Search</h2>
  {#if data && kept.length}{@render tiles(searchTiles)}{/if}
  <div class="grid">
    {#snippet searchChart()}
      {#if kept.length}
        <StatChart label="Emote searches per day" rows={kept} {size} series={[
          { key: 'searches', label: 'All searches', how: 'sum', color: 1 },
          { key: 'searchesEmpty', label: 'Found nothing', how: 'sum', color: 2 },
        ]} />
      {:else}<p class="none">{none}</p>{/if}
    {/snippet}
    {@render panel('Searches', 'By text, first page; found nothing against all', searchChart)}

    {#snippet missList()}
      {#if !ins.zeroSearches.length}
        <p class="none">No search found nothing in this range.</p>
      {:else}
        <ol class="list">
          <li class="head" aria-hidden="true"><span></span><span>Search</span><span class="num">Times</span></li>
          {#each ins.zeroSearches as m, i (m.query)}
            <li><span class="rank">{i + 1}</span><bdi class="text">{m.query}</bdi><span class="num">{count(m.count)}<span class="sr-only"> times</span></span></li>
          {/each}
        </ol>
      {/if}
    {/snippet}
    {@render panel('Searches that found nothing', range === '0' ? 'Top 20, the last 90 days' : `Top 20, last ${range} days (90 kept)`, missList)}
  </div>
</section>

<!-- Review. -->
<section class="group" aria-labelledby="in-review">
  <h2 class="group-title" id="in-review">Review</h2>
  {#if data && kept.length}{@render tiles(reviewTiles)}{/if}
  <div class="grid">
    {#snippet queueChart()}
      {#if kept.length}<StatChart label="Emotes waiting for review" rows={kept} {size} series={[{ key: 'queuePending', label: 'Waiting', how: 'last', color: 1 }]} />{:else}<p class="none">{none}</p>{/if}
    {/snippet}
    {@render panel('Review queue', 'Emotes waiting at the end of each day', queueChart)}

    {#snippet verdictChart()}
      {#if kept.length}
        <StatChart label="Time from upload to a verdict" rows={kept.filter((d) => d.reviewMedianMinutes > 0)} {size} {since} format={fmtMin} series={[
          { key: 'reviewMedianMinutes', label: 'Median', how: 'mean', color: 1 },
          { key: 'reviewP90Minutes', label: 'Slowest tenth', how: 'mean', color: 2 },
        ]} />
      {:else}<p class="none">{none}</p>{/if}
    {/snippet}
    {@render panel('Time to a verdict', 'Minutes from upload to a person’s decision, by day reviewed', verdictChart)}

    {#snippet failedChart()}
      {#if kept.length}<StatChart label="Failed uploads" rows={kept} {size} kind="columns" series={[{ key: 'uploadsFailed', label: 'Failed', how: 'sum', color: 2 }]} />{:else}<p class="none">{none}</p>{/if}
    {/snippet}
    {@render panel('Failed uploads', 'Processing gave up for good', failedChart)}
  </div>
</section>

<!-- Developers. -->
<section class="group" aria-labelledby="in-dev">
  <h2 class="group-title" id="in-dev">Developers</h2>
  <p class="note top">Registered developer apps and active app sessions aren’t counted: developer apps aren’t on the platform yet.</p>
  <div class="grid">
    {#snippet keysChart()}
      {#if kept.length}
        <StatChart label="Developer API keys" rows={kept} {size} series={[
          { key: 'apiKeys', label: 'Keys made', how: 'last', color: 1 },
          { key: 'apiKeysUsed', label: 'Used in 30 days', how: 'last', color: 2 },
        ]} />
      {:else}<p class="none">{none}</p>{/if}
    {/snippet}
    {@render panel('API keys', 'Made, and used in the 30 days before', keysChart)}

    {#snippet signInsChart()}
      {#if kept.length}<StatChart label="Desktop app sign-ins" rows={kept} {size} kind="columns" series={[{ key: 'appSignIns', label: 'Sign-ins', how: 'sum', color: 1 }]} />{:else}<p class="none">{none}</p>{/if}
    {/snippet}
    {@render panel('App sign-ins', 'Desktop app sign-ins per day', signInsChart)}

    {#snippet hooksChart()}
      {#if kept.length}
        <StatChart label="Webhook deliveries" rows={kept} {size} series={[
          { key: 'webhookDeliveries', label: 'Deliveries', how: 'sum', color: 1 },
          { key: 'webhookFailures', label: 'Failed', how: 'sum', color: 2 },
        ]} />
      {:else}<p class="none">{none}</p>{/if}
    {/snippet}
    {@render panel('Webhooks', 'Deliveries and failures per day', hooksChart)}

    {#snippet limitedChart()}
      {#if kept.length}<StatChart label="Requests refused by a rate limit" rows={kept} {size} kind="columns" series={[{ key: 'rateLimited', label: 'Refused', how: 'sum', color: 2 }]} />{:else}<p class="none">{none}</p>{/if}
    {/snippet}
    {@render panel('Rate limits', 'Requests refused per day', limitedChart)}
  </div>
</section>

<!-- Load. -->
<section class="group" aria-labelledby="in-load">
  <h2 class="group-title" id="in-load">Load</h2>
  {#if data && kept.length}{@render tiles(loadTiles)}{/if}
  <div class="grid">
    {#snippet wsChart()}
      {#if kept.length}
        <StatChart label="Live connections" rows={kept} {size} {since} series={[
          { key: 'wsPeak', label: 'Highest', how: 'max', color: 1 },
          { key: 'wsAverage', label: 'Average', how: 'mean', color: 2 },
        ]} />
      {:else}<p class="none">{none}</p>{/if}
    {/snippet}
    {@render panel('Live connections', 'Sampled each minute, per API server', wsChart)}

    {#snippet errorsChart()}
      {#if kept.length}<StatChart label="API server errors" rows={kept} {size} kind="columns" series={[{ key: 'serverErrors', label: 'Server errors', how: 'sum', color: 2 }]} />{:else}<p class="none">{none}</p>{/if}
    {/snippet}
    {@render panel('Server errors', 'API answers with a 5xx status', errorsChart)}

    {#snippet latencyChart()}
      {#if kept.length}
        <StatChart label="API answer time, 95th percentile" rows={kept.filter((d) => d.requests > 0)} {size} {since} format={fmtMs} series={[{ key: 'latencyP95Ms', label: '95th percentile', how: 'mean', color: 1 }]} />
      {:else}<p class="none">{none}</p>{/if}
    {/snippet}
    {@render panel('Answer time', '95% of answers were faster, to the nearest bucket', latencyChart)}
  </div>
</section>

<!-- Platforms. -->
<section class="group" aria-labelledby="in-plat">
  <h2 class="group-title" id="in-plat">Platforms</h2>
  <div class="grid">
    {#snippet platTable()}
      {#if !platformRows.length}
        <p class="none">{none}</p>
      {:else}
        <table class="funnel plain">
          <caption class="sr-only">Twitch and Kick channels</caption>
          <thead><tr><th scope="col">Platform</th><th scope="col">Channels</th><th scope="col">Active in 30 days</th><th scope="col">Made in range</th></tr></thead>
          <tbody>
            {#each platformRows as p (p.label)}
              <tr><th scope="row">{p.label}</th><td>{count(p.channels)}</td><td>{count(p.active)} <span class="dim">{percentText(ratio(p.active, p.channels))}</span></td><td>+{count(p.made)}</td></tr>
            {/each}
          </tbody>
        </table>
        <p class="note">Active: the channel switched its set or put an emote in the set it shows in the last 30 days.</p>
      {/if}
    {/snippet}
    {@render panel('Twitch and Kick', 'Channels now', platTable)}

    {#snippet activeChart()}
      {#if kept.length}
        <StatChart label="Active channels" rows={kept} {size} series={[
          { key: 'activeChannelsTwitch', label: 'Twitch', how: 'last', color: 1 },
          { key: 'activeChannelsKick', label: 'Kick', how: 'last', color: 2 },
        ]} />
      {:else}<p class="none">{none}</p>{/if}
    {/snippet}
    {@render panel('Active channels', 'Changed their emotes in the 30 days before', activeChart)}

    {#snippet madeChart()}
      {#if kept.length}
        <StatChart label="Channels made per platform" rows={kept} {size} kind="columns" series={[
          { key: 'channelsNewTwitch', label: 'Twitch', how: 'sum', color: 1 },
          { key: 'channelsNewKick', label: 'Kick', how: 'sum', color: 2 },
        ]} />
      {:else}<p class="none">{none}</p>{/if}
    {/snippet}
    {@render panel('Channels made', 'Per platform per day', madeChart)}
  </div>
</section>

<!-- Cosmetics. -->
<section class="group" aria-labelledby="in-cos">
  <h2 class="group-title" id="in-cos">Cosmetics</h2>
  <div class="grid">
    {#snippet badgeList()}
      {@render cosmetics(ins.badges)}
    {/snippet}
    {@render panel('Badges', 'Accounts showing and owning each, now', badgeList)}
    {#snippet paintList()}
      {@render cosmetics(ins.paints)}
    {/snippet}
    {@render panel('Paints', 'Accounts showing and owning each, now', paintList)}
  </div>
</section>

{#snippet cosmetics(list: Insights['badges'])}
  {#if !list.length}
    <p class="none">No account shows one yet.</p>
  {:else}
    <ol class="list">
      <li class="head" aria-hidden="true"><span></span><span>Name</span><span class="num">Showing</span><span class="num">Owning</span></li>
      {#each list as c, i (c.id)}
        <li class="four"><span class="rank">{i + 1}</span><bdi class="text">{c.name}</bdi><span class="num">{count(c.shown)}<span class="sr-only"> showing it</span></span><span class="num dim">{count(c.owned)}<span class="sr-only"> own it</span></span></li>
      {/each}
    </ol>
  {/if}
{/snippet}

<style>
  .group { display: grid; gap: 14px; min-width: 0; }
  .group-title { margin: 0; padding-top: 8px; font-size: var(--t-h3, 15px); font-weight: 600; color: var(--text); border-top: 1px solid var(--border-strong); }
  .grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(min(100%, 420px), 1fr)); gap: 28px; align-items: start; }
  .wide { min-width: 0; }
  .stale { opacity: .55; transition: opacity var(--base); }
  .panel { min-width: 0; border-top: 1px solid var(--border); }
  .panel header { display: flex; flex-wrap: wrap; align-items: baseline; gap: 2px 10px; min-height: 40px; padding: 10px 0 6px; }
  .panel header .hint { font-size: var(--t-fine); color: var(--dim); }
  .hold { min-height: 232px; }
  .none { margin: 0; padding: 8px 0 16px; font-size: var(--t-small); color: var(--muted); }
  .note { margin: 8px 0 0; font-size: var(--t-fine); color: var(--dim); max-width: 760px; }
  .note.top { margin: -6px 0 0; }

  .tiles { container-type: inline-size; margin: 0; display: grid; grid-template-columns: repeat(auto-fill, minmax(max(150px, calc(25% - 1px)), 1fr)); border-top: 1px solid var(--border); border-left: 1px solid var(--border); }
  .tiles > div { display: grid; gap: 4px; align-content: start; min-width: 0; padding: 12px 14px; border-right: 1px solid var(--border); border-bottom: 1px solid var(--border); }
  .tiles dt { font-size: var(--t-label); font-weight: 600; letter-spacing: .06em; text-transform: uppercase; color: var(--dim); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .tiles .v { margin: 0; font-family: var(--font-mono); font-size: clamp(16px, 5.4cqi, 22px); font-weight: 600; line-height: 1.15; font-variant-numeric: tabular-nums; color: var(--text); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .tiles .d { margin: 0; min-height: 18px; font-size: var(--t-fine); color: var(--muted); }
  .tiles .d span { font-family: var(--font-mono); font-weight: 600; font-variant-numeric: tabular-nums; color: var(--text); }
  .tiles .d .up { color: var(--green); }
  .tiles .d .down { color: var(--red); }

  .scroll { overflow-x: auto; }
  /* Numbers sit right-aligned under right-aligned headings, the first column left. */
  .funnel { width: 100%; border-collapse: collapse; font-size: var(--t-small); }
  .funnel th, .funnel td { padding: 8px 12px 8px 0; border-bottom: 1px solid var(--border); text-align: right; font-weight: 400; white-space: nowrap; }
  .funnel thead th { font-size: var(--t-label); font-weight: 600; letter-spacing: .06em; text-transform: uppercase; color: var(--dim); }
  .funnel th[scope='row'], .funnel thead th:first-child { text-align: left; }
  .funnel td, .funnel th[scope='row'] { font-family: var(--font-mono); font-variant-numeric: tabular-nums; color: var(--text); }
  .funnel th:last-child, .funnel td:last-child { padding-right: 0; }
  .dim { color: var(--muted); }

  .list { list-style: none; margin: 0; padding: 0; }
  .list li { display: grid; grid-template-columns: 1.75rem minmax(0, 1fr) 4.5rem; align-items: center; gap: 10px; min-height: 40px; border-bottom: 1px solid var(--border); font-size: var(--t-small); }
  .list li.four { grid-template-columns: 1.75rem minmax(0, 1fr) 5rem 4.5rem; }
  .list .head { min-height: 28px; font-size: var(--t-label); font-weight: 600; letter-spacing: .06em; text-transform: uppercase; color: var(--dim); }
  .list .head:has(span:nth-child(4)) { grid-template-columns: 1.75rem minmax(0, 1fr) 5rem 4.5rem; }
  .rank { font-family: var(--font-mono); font-size: var(--t-fine); color: var(--dim); font-variant-numeric: tabular-nums; text-align: right; }
  .text { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; color: var(--text); }
  .num { font-family: var(--font-mono); font-variant-numeric: tabular-nums; text-align: right; color: var(--text); }
  .num.dim { color: var(--muted); }
  :global(html[data-input='touch']) .list li { min-height: 48px; }
  @media (prefers-reduced-motion: reduce) { :global(html:not([data-motion='full'])) .stale { transition: none; } }
</style>
