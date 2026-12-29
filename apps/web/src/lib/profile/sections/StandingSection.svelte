<script lang="ts">
  // A profile → Upload standing (/standing; ADR 0041, amendments 1 and 2): public, on every
  // profile (the API leaves private emotes unnamed for anyone but the owner and staff with
  // users.karma, and never says who did what). While staff have granted instant approval the rating is paused: the tab shows it
  // greyed out under "Paused: instant approval granted by staff". In layers, the most
  // important first: the points with one bar towards instant approval (points from imports don't count
  // towards it) and one sentence; three tiles (streak, next
  // decay, lowest and highest); the points over time as steps with the 100 line (each change a dot:
  // hover or focus it for what happened); the recent changes (10, then Show more); and the rules,
  // folded. The Overview keeps a short summary that links here.
  import { onMount } from 'svelte';
  import { gql } from '$lib/api';
  import Icon from '$lib/components/Icon.svelte';
  import Problem from '$lib/components/Problem.svelte';
  import Section from '$lib/components/Section.svelte';
  import State from '$lib/components/State.svelte';
  import { clean, count, date } from '$lib/format';
  import type { KarmaFieldsFragment, KarmaHistoryFieldsFragment } from '$lib/gql/graphql';
  import { ACCOUNT_KARMA_HISTORY, MY_KARMA_HISTORY } from '$lib/queries';
  import PageHead from '$lib/tool/PageHead.svelte';
  import { approvalsTo, kindLabel, points, signed, stepChart, type Dot } from '../karma-chart';
  import { loadStandingRules, standingRules } from '$lib/standing/live.svelte';
  import { stepBands } from '$lib/standing/rules';

  let { accountId, mine = true }: { accountId: string; mine?: boolean } = $props();

  const FIRST = 200;
  const PAGE = 10;
  let karma = $state<KarmaFieldsFragment | null>(null);
  let history = $state<KarmaHistoryFieldsFragment | null>(null);
  let failed = $state(false);
  let shown = $state(PAGE);

  async function load() {
    failed = false;
    try {
      if (mine) {
        const r = await gql(MY_KARMA_HISTORY, { first: FIRST });
        karma = r.myKarma;
        history = r.myKarmaHistory;
      } else {
        const r = await gql(ACCOUNT_KARMA_HISTORY, { accountId, first: FIRST });
        karma = r.accountKarma;
        history = r.accountKarmaHistory;
      }
    } catch {
      failed = true;
    }
  }
  onMount(() => {
    void load();
    void loadStandingRules();
  });
  // The numbers the words quote (ADR 0070): the live rules, today's until they load.
  const rules = $derived(standingRules());

  const toGo = $derived(karma ? Math.max(0, karma.threshold - karma.points) : 0);
  const pct = $derived(karma ? Math.round((Math.min(Math.max(karma.points, 0), karma.threshold) / karma.threshold) * 100) : 0);
  const needed = $derived(karma ? approvalsTo(toGo, karma.streak, rules) : 0);
  const status = $derived.by(() => {
    if (!karma) return '';
    const who = mine ? 'You have' : 'This account has';
    if (karma.paused) return `${who} instant approval from staff: new uploads are listed without waiting for review, and nothing changes the points until it ends.`;
    if (karma.instantApproval) return `${who} instant approval: new uploads are listed without waiting for review.${karma.points > karma.threshold ? ` ${points(karma.points - karma.threshold)} above it, so an unlisting can be absorbed.` : ''}`;
    if (needed === null) return `${points(toGo)} more to instant approval.`;
    return `${points(toGo)} more to instant approval: about ${count(needed)} more ${needed === 1 ? 'approval' : 'approvals'} at ${mine ? 'your' : 'the'} current streak.`;
  });
  const range = $derived(history?.series.length ? { lo: Math.min(...history.series.map((p) => p.points)), hi: Math.max(...history.series.map((p) => p.points)) } : null);

  // The chart, drawn at the width it gets.
  let width = $state(640);
  const box = $derived({ width, height: 200, left: 36, right: 8, top: 14, bottom: 24 });
  const chart = $derived(karma && history ? stepChart(history.series, karma.threshold, box) : null);
  // The dots are the changes, oldest first (the events are newest first).
  const dotEvents = $derived(history ? history.events.slice().reverse() : []);
  let active = $state<number | null>(null);
  /** What a dot stands for: one change, or several too close together to tell apart. */
  function about(d: Dot) {
    const es = dotEvents.slice(d.first, d.last + 1);
    const first = es[0];
    const one = es.length === 1 ? first : null;
    const from = first ? date(first.at) : date(d.at);
    return {
      dot: d,
      when: from === date(d.at) ? from : `${from} to ${date(d.at)}`,
      what: one ? kindLabel(one.kind, rules) : `${count(es.length)} changes`,
      name: one?.emoteName ?? null,
      delta: es.reduce((n, e) => n + e.delta, 0),
    };
  }
  const tip = $derived(active !== null && chart?.dots[active] ? about(chart.dots[active]) : null);
  let chartEl = $state<HTMLElement>();
  let focusAt = $state<number | null>(null);
  function stepDot(ev: KeyboardEvent, i: number) {
    const n = chart?.dots.length ?? 0;
    const to = ev.key === 'ArrowRight' ? i + 1 : ev.key === 'ArrowLeft' ? i - 1 : ev.key === 'Home' ? 0 : ev.key === 'End' ? n - 1 : null;
    if (to === null || to < 0 || to >= n) return;
    ev.preventDefault();
    focusAt = to;
    chartEl?.querySelectorAll<HTMLButtonElement>('button.dot')[to]?.focus();
  }
  const chartLabel = $derived(
    karma && history ? `Points over time, from ${count(history.series[0]?.points ?? 0)} to ${count(karma.points)} now. Instant approval at ${count(karma.threshold)}.` : '',
  );
  const emoteHref = (id: string) => `/emotes/${encodeURIComponent(id)}`;
</script>

<PageHead title="Upload standing" line={mine ? 'What your uploads have earned, and what changed it. Anyone can see this page.' : 'What this account’s uploads have earned, and what changed it.'} />

{#if failed}
  <Problem cause="server" level={2} onretry={load} />
{:else if !karma || !history}
  <State kind="loading" title="Loading standing…" />
{:else}
  {#if karma.paused}
    <p class="paused-note" role="status" data-testid="standing-paused"><Icon name="pause" size={14} />Paused: instant approval granted by staff</p>
  {/if}
  <div class="standing" class:paused={karma.paused}>
  <!-- 1. Where it stands. -->
  <div class="head">
    <p class="big"><span class:warn={karma.points < 0}>{count(karma.points)}</span><span class="of">{karma.points === 1 ? ' point' : ' points'}</span></p>
    <span class="track" role="meter" aria-label="Points toward instant approval" aria-valuemin={0} aria-valuemax={karma.threshold} aria-valuenow={Math.max(0, Math.min(karma.points, karma.threshold))}><i class:done={karma.instantApproval} style:width="{pct}%"></i></span>
    <p class="status">{status}</p>
  </div>

  <!-- 2. The three numbers that move it. -->
  <dl class="tiles">
    <div><dt>Streak</dt><dd>{count(karma.streak)}</dd><span class="sub">Next approval {signed(karma.nextApprovalAdds)}</span></div>
    <div><dt>Next decay</dt><dd>{#if karma.nextDecayAt}<span class="mono">{date(karma.nextDecayAt)}</span>{:else}None{/if}</dd><span class="sub">{karma.paused ? 'Paused' : karma.nextDecayAt ? `-${count(rules.decayPoints)} unless there is an upload first` : karma.points <= rules.decayFloor ? `Time takes nothing below ${count(rules.decayFloor)}` : 'No upload yet'}</span></div>
    <div><dt>Lowest / highest</dt><dd>{range ? `${count(range.lo)} / ${count(range.hi)}` : '0 / 0'}</dd><span class="sub">Over the changes below</span></div>
  </dl>

  <!-- 3. Over time. -->
  <Section title="Points over time" id="st-chart">
    <div class="chart" bind:clientWidth={width} bind:this={chartEl}>
      {#if chart}
        <svg viewBox="0 0 {box.width} {box.height}" width={box.width} height={box.height} role="img" aria-label={chartLabel}>
          {#each chart.ticks as t (t)}
            <line class="grid" class:zero={t === 0} x1={box.left} x2={box.width - box.right} y1={chart.y(t)} y2={chart.y(t)} />
            <text class="tick" x={box.left - 6} y={chart.y(t)} dy="0.32em" text-anchor="end">{count(t)}</text>
          {/each}
          <line class="goal" x1={box.left} x2={box.width - box.right} y1={chart.y(karma.threshold)} y2={chart.y(karma.threshold)} />
          <text class="goal-l" x={box.width - box.right} y={chart.y(karma.threshold) - 5} text-anchor="end">Instant approval</text>
          <path class="area" d={chart.area} />
          <path class="step" d={chart.line} />
          <text class="tick" x={box.left} y={box.height - 6}>{date(new Date(chart.from).toISOString())}</text>
          <text class="tick" x={box.width - box.right} y={box.height - 6} text-anchor="end">Now</text>
        </svg>
        <!-- The dots as buttons over the drawing: one tab stop, ← → move between the changes. -->
        {#each chart.dots as d, i (i)}
          {@const a = about(d)}
          <button type="button" class="dot" class:on={active === i} tabindex={i === (focusAt ?? chart.dots.length - 1) ? 0 : -1} onkeydown={(ev) => stepDot(ev, i)} style:left="{d.x}px" style:top="{d.y}px"
            aria-label="{a.when}: {a.what}{a.name ? ` ${a.name}` : ''}, {signed(a.delta)}, {points(d.points)}"
            onpointerenter={() => (active = i)} onpointerleave={() => (active = null)} onfocus={() => (active = focusAt = i)} onblur={() => (active = null)}></button>
        {/each}
        {#if tip}
          <div class="tip" role="presentation" style:left="{tip.dot.x}px" style:top="{tip.dot.y}px" class:flip={tip.dot.x > box.width / 2}>
            <span class="tip-d mono">{tip.when}</span>
            <span>{tip.what}{#if tip.name}: <bdi>{clean(tip.name)}</bdi>{/if}</span>
            <span class="tip-n"><b class:up={tip.delta > 0} class:down={tip.delta < 0}>{signed(tip.delta)}</b> to {count(tip.dot.points)}</span>
          </div>
        {/if}
      {/if}
    </div>
  </Section>

  <!-- 4. What changed it. -->
  <Section title="Recent changes" count={history.events.length ? count(history.events.length) : undefined} id="st-changes">
    {#if history.events.length}
      <ul class="changes">
        {#each history.events.slice(0, shown) as e, i (i)}
          <li>
            <span class="when mono">{date(e.at)}</span>
            <span class="what">{kindLabel(e.kind, rules)}{#if e.emoteName}<span class="em">{#if e.emoteId}<a href={emoteHref(e.emoteId)}><bdi>{clean(e.emoteName)}</bdi></a>{:else}<bdi>{clean(e.emoteName)}</bdi> (deleted){/if}</span>{/if}</span>
            <span class="delta" class:up={e.delta > 0} class:down={e.delta < 0}>{signed(e.delta)}</span>
            <span class="after">{count(e.pointsAfter)}</span>
          </li>
        {/each}
      </ul>
      {#if shown < history.events.length}
        <button type="button" class="ui-btn secondary small more" onclick={() => (shown += PAGE * 2)}>Show more</button>
      {/if}
    {:else}
      <p class="ui-hint pad">No changes yet. Approved uploads add points here.</p>
    {/if}
  </Section>

  <!-- 5. The rules, folded. -->
  <details class="rules">
    <summary><span class="chev"><Icon name="chevron-right" size={14} /></span>How it works</summary>
    <dl>
      {#each stepBands(rules) as b, i (i)}
        <div><dt>{i === 0 ? `Approved upload, ${b.label}` : b.label[0].toUpperCase() + b.label.slice(1)}</dt><dd class="up">{signed(b.points)}</dd></div>
      {/each}
      <div><dt>Listing denied or unlisted</dt><dd class="down">{signed(-rules.deniedPenalty)}</dd></div>
      <div><dt>Removed by staff</dt><dd class="down">{signed(-rules.removedPenalty)}</dd></div>
      {#if rules.decayPoints > 0}<div><dt>Every {count(rules.decayDays)} {rules.decayDays === 1 ? 'day' : 'days'} without an upload or import, down to {count(rules.decayFloor)}</dt><dd class="down">{signed(-rules.decayPoints)}</dd></div>{/if}
      <div><dt>Lowest possible</dt><dd>{count(karma.floor)}</dd></div>
      <div><dt>Instant approval from</dt><dd>{count(karma.threshold)}</dd></div>
    </dl>
    <p class="ui-hint pad">A denial, unlisting or removal also ends the streak. Any upload or import counts against the {count(rules.decayDays)} {rules.decayDays === 1 ? 'day' : 'days'}, approved or not, so a long review queue never costs points, and time alone never takes points below {count(rules.decayFloor)}. Points go on above {count(karma.threshold)}, so an unlisting there doesn’t take instant approval away. Imported emotes and uploads approved instantly earn nothing, each emote counts once, and a listing decision on an emote kept unlisted by choice never counts (a removal does). While staff have granted instant approval, nothing changes the points.</p>
  </details>
  </div>
{/if}

<style>
  .mono { font-family: var(--font-mono); font-weight: 500; }
  /* Paused by the staff flag: the standing greyed out under one line that says why. */
  .paused-note { display: flex; align-items: center; gap: 8px; margin: 0 0 16px; padding: 10px 12px; border: 1px solid var(--border-strong); border-radius: var(--radius); font-size: var(--t-small); font-weight: 600; color: var(--text); }
  .paused-note :global(.icon) { color: var(--muted); }
  .standing.paused { filter: grayscale(1); opacity: .6; }
  .up { color: var(--green); }
  .down { color: var(--red); }
  .warn { color: var(--yellow); }

  .head { display: grid; gap: 10px; margin: 0 0 20px; }
  .big { margin: 0; font-size: 28px; font-weight: 600; line-height: 1; font-variant-numeric: tabular-nums; }
  .of { font-size: var(--t-small); font-weight: 500; color: var(--muted); }
  .track { display: block; height: 6px; border-radius: var(--radius-sm); background: var(--border); overflow: hidden; }
  .track i { display: block; height: 100%; border-radius: inherit; background: var(--primary); transition: width var(--base, .2s) var(--ease); }
  .track i.done { background: var(--green); }
  .status { margin: 0; font-size: var(--t-small); color: var(--muted); text-wrap: pretty; }

  .tiles { container-type: inline-size; margin: 0 0 24px; display: grid; grid-template-columns: repeat(auto-fit, minmax(180px, 1fr)); border-top: 1px solid var(--border); border-left: 1px solid var(--border); }
  .tiles > div { display: grid; gap: 6px; align-content: start; min-width: 0; padding: 12px 14px; border-right: 1px solid var(--border); border-bottom: 1px solid var(--border); }
  .tiles dt { font-size: var(--t-label, 12px); font-weight: 600; letter-spacing: .06em; text-transform: uppercase; color: var(--dim); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .tiles dd { margin: 0; font-size: 20px; font-weight: 600; line-height: 1.1; font-variant-numeric: tabular-nums; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .sub { font-size: var(--t-fine); color: var(--muted); }

  .chart { position: relative; width: 100%; min-width: 0; margin: 4px 0 12px; }
  .chart svg { display: block; max-width: 100%; height: auto; }
  .grid { stroke: var(--border); stroke-width: 1; }
  .grid.zero { stroke: var(--border-strong); }
  .goal { stroke: var(--muted); stroke-width: 1; stroke-dasharray: 3 4; }
  .goal-l { fill: var(--muted); font-size: 11px; font-weight: 600; }
  .tick { fill: var(--muted); font-size: 11px; font-variant-numeric: tabular-nums; }
  .area { fill: var(--primary); opacity: .08; stroke: none; }
  .step { fill: none; stroke: var(--primary); stroke-width: 1.75; stroke-linejoin: round; }
  /* A 24px target around a 6px dot. */
  .dot { position: absolute; width: 24px; height: 24px; margin: -12px 0 0 -12px; padding: 0; border: 0; border-radius: 50%; background: transparent; cursor: default; }
  .dot::after { content: ''; position: absolute; inset: 9px; border-radius: 50%; background: var(--primary); box-shadow: 0 0 0 2px var(--bg); }
  .dot.on::after { inset: 7px; }
  .dot:focus-visible { outline: 2px solid var(--focus-ring); outline-offset: -2px; }
  .tip { position: absolute; z-index: 1; display: grid; gap: 2px; width: max-content; max-width: min(240px, 50% - 12px); padding: 8px 10px; transform: translate(12px, -50%); pointer-events: none;
    border: 1px solid var(--border-strong); border-radius: var(--radius); background: var(--elevated); box-shadow: var(--shadow-pop); font-size: var(--t-fine); color: var(--text); }
  .tip.flip { transform: translate(calc(-100% - 12px), -50%); }
  .tip-d { color: var(--muted); }
  .tip-n { color: var(--muted); font-variant-numeric: tabular-nums; }
  .tip-n b { font-weight: 600; }

  .changes { list-style: none; margin: 0; padding: 0; }
  .changes li { display: grid; grid-template-columns: 6.5rem minmax(0, 1fr) 3.5rem 3.5rem; align-items: center; gap: 12px; min-height: 40px; padding: 6px 0; border-bottom: 1px solid var(--border); font-size: var(--t-small); }
  .when { font-size: 12px; color: var(--muted); white-space: nowrap; }
  .what { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .em { color: var(--muted); }
  .em::before { content: ' · '; }
  .em a { color: var(--text); font-weight: 600; text-decoration: underline; text-decoration-color: var(--border-strong); text-underline-offset: 3px; }
  .delta { text-align: right; font-weight: 600; font-variant-numeric: tabular-nums; }
  .after { text-align: right; color: var(--muted); font-variant-numeric: tabular-nums; }
  .more { margin: 12px 0 0; }
  @media (max-width: 479.98px) {
    .changes li { grid-template-columns: minmax(0, 1fr) auto auto; row-gap: 2px; }
    .when { grid-column: 1 / -1; }
  }

  .rules { margin: 24px 0 0; border-top: 1px solid var(--border); }
  .rules summary { display: flex; align-items: center; gap: 8px; min-height: 44px; font-size: var(--t-ui); font-weight: 600; cursor: pointer; list-style: none; border-radius: var(--radius); }
  .rules summary::-webkit-details-marker { display: none; }
  .rules summary:focus-visible { outline: 2px solid var(--focus-ring); outline-offset: 2px; }
  .chev { display: grid; place-items: center; color: var(--muted); transition: rotate var(--fast) var(--ease); }
  .rules[open] .chev { rotate: 90deg; }
  .rules dl { margin: 0; }
  .rules dl > div { display: flex; justify-content: space-between; gap: 16px; min-height: 40px; align-items: center; padding: 8px 0; border-bottom: 1px solid var(--border); font-size: var(--t-small); }
  .rules dt { color: var(--muted); }
  .rules dd { margin: 0; font-weight: 600; font-variant-numeric: tabular-nums; white-space: nowrap; }
  .pad { margin: 0; padding: 12px 0 14px; }

  @media (forced-colors: active) {
    .step { stroke: CanvasText; }
    .dot::after, .track i { background: Highlight; }
  }
  @media (prefers-reduced-motion: reduce) { :global(html:not([data-motion='full'])) .track i, :global(html:not([data-motion='full'])) .chev { transition: none; } }
</style>
