<script lang="ts" generics="T extends Row">
  // One chart of the statistics page (ADR 0072): lines (one series gets a faint wash under it) or
  // stacked columns over days, weeks or months, on one axis. A legend for two or more series,
  // a crosshair with one tooltip listing every series at the date under the pointer, the same
  // with the arrow keys once the chart has focus (Home and End jump, Escape clears), and a table
  // of every value under it. Colours are the validated categorical slots (dataviz), the same
  // three in both themes' own steps; text stays in the text tokens. A second series is also
  // dashed, so it never hangs on colour alone.
  import { compact, count } from '$lib/format';
  import { axis, buckets, reduce, type BucketSize, type Row, type Series } from './stats';
  type Props = {
    /** The chart's name, for screen readers and the table. */
    label: string;
    rows: T[];
    size: BucketSize;
    series: Series<T>[];
    kind?: 'line' | 'columns';
    /** The first counted day, for series averaged per day (signed-in users, visitors). */
    since?: string | null;
    format?: (n: number) => string;
    height?: number;
  };
  let { label, rows, size, series, kind = 'line', since = null, format = count, height = 172 }: Props = $props();

  const id = $props.id();
  let width = $state(640);
  const PAD = { left: 44, right: 10, top: 10, bottom: 24 };

  const groups = $derived(buckets(rows, size));
  const values = $derived(groups.map((b) => series.map((s) => reduce(b, s.key, s.how, since))));
  // Lines of totals only start the axis near their lowest value (a growing total over 0 is a flat
  // line); counts per day and columns start at 0.
  const totals = $derived(kind === 'line' && series.every((s) => s.how === 'last'));
  const top = $derived.by(() => {
    let max = 0;
    let min = Infinity;
    for (const v of values) {
      const n = kind === 'columns' ? v.reduce<number>((a, x) => a + (x ?? 0), 0) : Math.max(0, ...v.map((x) => x ?? 0));
      if (n > max) max = n;
      for (const x of v) if (x !== null && x < min) min = x;
    }
    return axis(max, totals && Number.isFinite(min) ? min : 0);
  });
  const yMin = $derived(top[0]);
  const yMax = $derived(top[top.length - 1] || 1);
  const plotW = $derived(Math.max(40, width - PAD.left - PAD.right));
  const plotH = $derived(height - PAD.top - PAD.bottom);
  const n = $derived(groups.length);
  const band = $derived(n ? plotW / n : plotW);
  const xAt = (i: number) => (kind === 'columns' ? PAD.left + band * (i + 0.5) : n <= 1 ? PAD.left + plotW / 2 : PAD.left + (plotW * i) / (n - 1));
  const yAt = (v: number) => PAD.top + plotH - ((v - yMin) / (yMax - yMin || 1)) * plotH;
  const base = $derived(PAD.top + plotH);

  function linePath(si: number): string {
    let d = '';
    let pen = false;
    values.forEach((v, i) => {
      const x = v[si];
      if (x === null) {
        pen = false;
        return;
      }
      d += `${pen ? 'L' : 'M'}${xAt(i).toFixed(1)},${yAt(x).toFixed(1)}`;
      pen = true;
    });
    return d;
  }
  function areaPath(): string {
    const pts = values.map((v, i) => [i, v[0]] as const).filter(([, x]) => x !== null) as [number, number][];
    if (pts.length < 2) return '';
    const line = pts.map(([i, x], k) => `${k ? 'L' : 'M'}${xAt(i).toFixed(1)},${yAt(x).toFixed(1)}`).join('');
    return `${line}L${xAt(pts[pts.length - 1][0]).toFixed(1)},${base}L${xAt(pts[0][0]).toFixed(1)},${base}Z`;
  }
  // A column's segments, bottom up, with a 2px surface gap between them when the columns are wide
  // enough; only the top one gets the rounded data end.
  const barW = $derived(Math.max(1, Math.min(24, band - 2)));
  const gap = $derived(barW >= 6 ? 2 : 0);
  function segments(i: number): { d: string; color: number }[] {
    const out: { d: string; color: number }[] = [];
    let y = base;
    const parts = values[i].map((x, si) => ({ h: ((x ?? 0) / yMax) * plotH, color: series[si].color })).filter((p) => p.h > 0);
    parts.forEach((p, k) => {
      const topSeg = k === parts.length - 1;
      const h = Math.max(0.5, p.h - (k ? gap : 0));
      const y0 = y - (k ? gap : 0);
      const x0 = xAt(i) - barW / 2;
      const r = topSeg ? Math.min(4, barW / 2, h) : 0;
      const y1 = y0 - h;
      out.push({
        d: r
          ? `M${x0},${y0}V${y1 + r}Q${x0},${y1} ${x0 + r},${y1}H${x0 + barW - r}Q${x0 + barW},${y1} ${x0 + barW},${y1 + r}V${y0}Z`
          : `M${x0},${y0}V${y1}H${x0 + barW}V${y0}Z`,
        color: p.color,
      });
      y = y0 - h;
    });
    return out;
  }

  // The date under the pointer or picked with the keys.
  let active = $state<number | null>(null);
  let byKeys = $state(false);
  function onpointermove(e: PointerEvent) {
    const box = (e.currentTarget as SVGSVGElement).getBoundingClientRect();
    const x = ((e.clientX - box.left) / box.width) * width;
    const i = kind === 'columns' ? Math.floor((x - PAD.left) / band) : Math.round(((x - PAD.left) / plotW) * (n - 1));
    active = n ? Math.max(0, Math.min(n - 1, i)) : null;
    byKeys = false;
  }
  function onkeydown(e: KeyboardEvent) {
    if (!n) return;
    const now = active ?? n - 1;
    const next = e.key === 'ArrowLeft' ? now - 1 : e.key === 'ArrowRight' ? now + 1 : e.key === 'Home' ? 0 : e.key === 'End' ? n - 1 : null;
    if (e.key === 'Escape') {
      active = null;
      return;
    }
    if (next === null) return;
    e.preventDefault();
    active = Math.max(0, Math.min(n - 1, next));
    byKeys = true;
  }
  const shown = (v: number | null) => (v === null ? 'Not counted' : format(Math.round(v)));
  const said = $derived(
    active === null || !byKeys ? '' : `${groups[active].label}: ${series.map((s, si) => `${s.label} ${shown(values[active!][si])}`).join(', ')}`,
  );
  const tipLeft = $derived(active === null ? 0 : xAt(active));
  const flip = $derived(tipLeft > width * 0.6);
  const xLabels = $derived.by(() => {
    if (!n) return [];
    const picks = n === 1 ? [0] : width > 460 && n > 2 ? [0, Math.floor((n - 1) / 2), n - 1] : [0, n - 1];
    return picks.map((i) => ({ i, text: groups[i].label.replace('Week of ', '') }));
  });
</script>

<div class="chart" bind:clientWidth={width}>
  <!-- One series keeps an empty legend row, so charts side by side line up plot to plot and table to table. -->
  <ul class="legend" class:blank={series.length < 2} aria-hidden="true">
    {#each series as s, si (s.key)}
      <li><span class="key c{s.color}" class:col={kind === 'columns'} class:dash={kind === 'line' && si > 0}></span>{s.label}</li>
    {/each}
  </ul>
  <!-- A focusable group: the arrow keys walk its dates (the tooltip and a live line say each one). -->
  <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
  <div class="plot" tabindex="0" role="group" aria-label="{label}. Arrow keys move between dates." aria-describedby="{id}-tbl"
    {onkeydown} onblur={() => byKeys && (active = null)}>
    <svg viewBox="0 0 {width} {height}" width={width} {height} aria-hidden="true"
      {onpointermove} onpointerdown={onpointermove} onpointerleave={() => !byKeys && (active = null)}>
      <!-- Everything here is counted in whole numbers: a half step under 1 would read as a second 0. -->
      {#each top.filter(Number.isInteger) as t (t)}
        <line class="grid" class:zero={t === 0} x1={PAD.left} x2={width - PAD.right} y1={yAt(t)} y2={yAt(t)} />
        <text class="tick" x={PAD.left - 8} y={yAt(t) + 4} text-anchor="end">{compact(t)}</text>
      {/each}
      {#each xLabels as l (l.i)}
        <text class="tick" x={xAt(l.i)} y={height - 6}
          text-anchor={l.i === 0 && n > 1 ? 'start' : l.i === n - 1 && n > 1 ? 'end' : 'middle'}
          dx={kind === 'line' ? 0 : l.i === 0 ? -barW / 2 : l.i === n - 1 ? barW / 2 : 0}>{l.text}</text>
      {/each}
      {#if kind === 'columns'}
        {#each values as _, i (i)}
          {#each segments(i) as seg, k (k)}<path class="bar c{seg.color}" class:dim={active !== null && active !== i} d={seg.d} />{/each}
        {/each}
      {:else}
        {#if series.length === 1 && yMin === 0}<path class="area c{series[0].color}" d={areaPath()} />{/if}
        {#each series as s, si (s.key)}
          <path class="line c{s.color}" class:dash={si > 0} d={linePath(si)} />
        {/each}
      {/if}
      {#if active !== null}
        <line class="cross" x1={xAt(active)} x2={xAt(active)} y1={PAD.top} y2={base} />
        {#if kind === 'line'}
          {#each series as s, si (s.key)}
            {@const v = values[active][si]}
            {#if v !== null}<circle class="dot c{s.color}" cx={xAt(active)} cy={yAt(v)} r="4" />{/if}
          {/each}
        {/if}
      {/if}
    </svg>
    {#if active !== null}
      <div class="tip" class:flip style:left="{tipLeft}px" aria-hidden="true">
        <span class="tip-d">{groups[active].label}</span>
        {#each series as s, si (s.key)}
          <span class="tip-r"><span class="key c{s.color}" class:dash={kind === 'line' && si > 0}></span><b>{shown(values[active][si])}</b> {s.label}</span>
        {/each}
      </div>
    {/if}
    <span class="sr-only" aria-live="polite">{said}</span>
  </div>
  <details class="tbl" id="{id}-tbl">
    <summary>Table</summary>
    <div class="scroll">
      <table>
        <caption class="sr-only">{label}</caption>
        <thead><tr><th scope="col">{size === 'day' ? 'Day' : size === 'week' ? 'Week' : 'Month'}</th>{#each series as s (s.key)}<th scope="col">{s.label}</th>{/each}</tr></thead>
        <tbody>
          {#each [...groups.keys()].reverse() as i (i)}
            <tr><th scope="row">{groups[i].label.replace('Week of ', '')}</th>{#each series as s, si (s.key)}<td>{shown(values[i][si])}</td>{/each}</tr>
          {/each}
        </tbody>
      </table>
    </div>
  </details>
</div>

<style>
  /* The categorical slots (dataviz reference palette, validated on these surfaces): blue, orange, aqua. */
  .chart { --s1: #338ced; --s2: #e76624; --s3: #00a888; position: relative; min-width: 0; }
  :global([data-theme='light']) .chart { --s1: #257de0; --s2: #f47230; --s3: #00b894; }
  .c1 { --c: var(--s1); }
  .c2 { --c: var(--s2); }
  .c3 { --c: var(--s3); }

  .legend { display: flex; flex-wrap: wrap; gap: 4px 14px; list-style: none; margin: 0 0 6px; padding: 0; font-size: var(--t-fine); color: var(--muted); }
  .legend li { display: inline-flex; align-items: center; gap: 6px; }
  .legend.blank { visibility: hidden; }
  .key { display: inline-block; flex: none; width: 14px; height: 0; border-top: 2px solid var(--c); border-radius: 1px; }
  .key.dash { border-top-style: dashed; }
  .key.col { width: 10px; height: 10px; border: 0; border-radius: var(--radius-sm); background: var(--c); }

  .plot { position: relative; border-radius: var(--radius); outline: none; touch-action: pan-y; }
  .plot:focus-visible { outline: 2px solid var(--focus-ring); outline-offset: 2px; }
  svg { display: block; overflow: visible; }
  .grid { stroke: var(--border); stroke-width: 1; shape-rendering: crispEdges; }
  .grid.zero { stroke: var(--border-strong); }
  .tick { fill: var(--dim); font-family: var(--font-mono); font-size: 11px; font-variant-numeric: tabular-nums; }
  .line { fill: none; stroke: var(--c); stroke-width: 2; stroke-linejoin: round; stroke-linecap: round; }
  .line.dash { stroke-dasharray: 5 4; }
  .area { fill: var(--c); opacity: .1; stroke: none; }
  .bar { fill: var(--c); transition: opacity var(--fast); }
  .bar.dim { opacity: .45; }
  .cross { stroke: var(--border-strong); stroke-width: 1; shape-rendering: crispEdges; }
  /* A 2px ring in the surface colour keeps the dot clear of the line under it. */
  .dot { fill: var(--c); stroke: var(--bg); stroke-width: 2; }

  .tip { position: absolute; top: 4px; z-index: 2; display: grid; gap: 3px; min-width: 140px; max-width: 260px; padding: 8px 10px; transform: translateX(12px); pointer-events: none;
    border: 1px solid var(--border-strong); border-radius: var(--radius); background: var(--elevated); box-shadow: var(--shadow-pop); font-size: var(--t-fine); color: var(--muted); }
  .tip.flip { transform: translateX(calc(-100% - 12px)); }
  .tip-d { color: var(--text); font-weight: 600; }
  .tip-r { display: flex; align-items: center; gap: 6px; white-space: nowrap; }
  .tip-r b { color: var(--text); font-family: var(--font-mono); font-weight: 600; font-variant-numeric: tabular-nums; }

  .tbl { margin-top: 4px; font-size: var(--t-fine); }
  .tbl summary { display: inline-flex; align-items: center; min-height: 28px; cursor: pointer; color: var(--muted); }
  .tbl summary:focus-visible { outline: 2px solid var(--focus-ring); outline-offset: 2px; border-radius: var(--radius); }
  .scroll { max-height: 240px; overflow: auto; overscroll-behavior: contain; border-top: 1px solid var(--border); }
  table { width: 100%; border-collapse: collapse; }
  th, td { padding: 4px 8px 4px 0; border-bottom: 1px solid var(--border); text-align: right; font-weight: 400; white-space: nowrap; }
  th[scope='row'], thead th:first-child { text-align: left; }
  thead th { position: sticky; top: 0; background: var(--bg); color: var(--dim); font-weight: 600; }
  td, th[scope='row'] { font-family: var(--font-mono); font-variant-numeric: tabular-nums; color: var(--text); }
  @media (hover: hover) { .tbl summary:hover { color: var(--text); } }
  @media (forced-colors: active) { .line, .bar, .dot { forced-color-adjust: none; } }
  @media (prefers-reduced-motion: reduce) { :global(html:not([data-motion='full'])) .bar { transition: none; } }
</style>
