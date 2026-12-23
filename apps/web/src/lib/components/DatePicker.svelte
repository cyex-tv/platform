<script lang="ts">
  // The calendar panel (no popover of its own): a title row, the year and month with a month back
  // and on, the week-day row (Monday first) and a 6 × 7 grid of days. Days outside the month are
  // dimmed, today has a ring, the picked day is filled with the accent, and days outside min/max
  // can't be picked. With `range`, two picks make a first and a last day, the days between tinted,
  // and the line under the grid spells out both ends.
  //
  // Keyboard: the grid is one Tab stop (roving tabindex). Arrows move a day or a week, PageUp and
  // PageDown a month (with Shift a year), Home and End to the week's start and end, Enter or Space
  // picks.
  //
  //   <DatePicker value={day} min="2026-01-01" onpick={(d) => (day = d)} />
  //   <DatePicker range from={a} to={b} onrange={(f, t) => …} />
  import { tick } from 'svelte';
  import Icon from './Icon.svelte';
  import { MONTHS, WEEKDAYS, addDays, addMonths, dayAllowed, dayName, dayOf, localDay, monthGrid, weekEnd, weekStart } from './date-input';

  type Props = {
    /** The picked day, `YYYY-MM-DD` (a datetime value is read for its day). */
    value?: string;
    /** Range mode: two picks make `from` and `to`. */
    range?: boolean;
    /** Show the Range switch in the title row. */
    rangeToggle?: boolean;
    from?: string;
    to?: string;
    min?: string;
    max?: string;
    /** The title row; defaults to "Pick a date" or "Pick a range". */
    title?: string;
    onpick?: (day: string) => void;
    onrange?: (from: string, to: string) => void;
  };
  let { value = '', range = $bindable(false), rangeToggle = false, from = '', to = '', min = '', max = '', title, onpick, onrange }: Props = $props();

  const uid = $props.id();
  const today = localDay();
  const lo = $derived(dayOf(min));
  const hi = $derived(dayOf(max));

  /** Where the view opens: the picked day, else today kept inside min and max. */
  function startDay(): string {
    const picked = range ? dayOf(from) || dayOf(to) : dayOf(value);
    if (picked) return picked;
    if (lo && today < lo) return lo;
    if (hi && today > hi) return hi;
    return today;
  }

  // svelte-ignore state_referenced_locally
  let cursor = $state(startDay());
  const viewYear = $derived(+cursor.slice(0, 4));
  const viewMonth = $derived(+cursor.slice(5, 7));
  const cells = $derived(monthGrid(viewYear, viewMonth));
  const weeks = $derived(Array.from({ length: 6 }, (_, i) => cells.slice(i * 7, i * 7 + 7)));

  // A new value from outside moves the view to it.
  let seen = '';
  $effect(() => {
    const d = range ? dayOf(from) : dayOf(value);
    if (d && d !== seen) cursor = d;
    seen = d;
  });

  // Range: the first pick waits here for the second; the day under the pointer previews the range.
  let pending = $state('');
  let hover = $state('');
  const shown = $derived.by((): [string, string] | null => {
    if (!range) {
      const d = dayOf(value);
      return d ? [d, d] : null;
    }
    if (pending) {
      const other = hover || pending;
      return pending <= other ? [pending, other] : [other, pending];
    }
    const a = dayOf(from);
    const b = dayOf(to);
    if (a && b) return a <= b ? [a, b] : [b, a];
    if (a || b) return [a || b, a || b];
    return null;
  });
  const readout = $derived.by(() => {
    if (pending) {
      const other = hover && hover !== pending ? hover : '';
      if (!other) return { first: pending, last: '' };
      return other < pending ? { first: other, last: pending } : { first: pending, last: other };
    }
    return { first: dayOf(from), last: dayOf(to) };
  });

  const allowed = (d: string) => dayAllowed(d, lo, hi);

  // The year list: around the view and today, never past min and max (a max of 9999-12-31 is not 8000 years of options).
  const years = $derived.by(() => {
    const near = Math.min(viewYear, +today.slice(0, 4));
    const far = Math.max(viewYear, +today.slice(0, 4));
    const first = Math.max(lo ? +lo.slice(0, 4) : 1, near - 100);
    const last = Math.min(hi ? +hi.slice(0, 4) : 9999, far + 50);
    const out: number[] = [];
    for (let y = Math.min(first, viewYear); y <= Math.max(last, viewYear); y++) out.push(y);
    return out;
  });
  /** Whether any day of a month is inside min and max. */
  const monthOpen = (y: number, m: number) => {
    const first = `${String(y).padStart(4, '0')}-${String(m).padStart(2, '0')}-01`;
    const last = addDays(addMonths(first, 1), -1);
    return !(hi && first > hi) && !(lo && last < lo);
  };
  const prev = $derived(addMonths(cursor, -1));
  const next = $derived(addMonths(cursor, 1));
  const canPrev = $derived(prev !== cursor && monthOpen(+prev.slice(0, 4), +prev.slice(5, 7)));
  const canNext = $derived(next !== cursor && monthOpen(+next.slice(0, 4), +next.slice(5, 7)));

  let grid = $state<HTMLDivElement>();

  /** Put focus on the roving day (the picked day, or the one the view opened on). */
  export async function focus() {
    await tick();
    grid?.querySelector<HTMLElement>(`[data-day="${cursor}"]`)?.focus({ preventScroll: true });
  }

  async function moveTo(day: string, keepFocus = true) {
    if (day < '0001-01-01' || day > '9999-12-31') return;
    cursor = day;
    if (pending && allowed(day)) hover = day;
    if (keepFocus) await focus();
  }

  function setYear(y: number) {
    cursor = addMonths(cursor, (y - viewYear) * 12);
  }
  function setMonth(m: number) {
    cursor = addMonths(cursor, m - viewMonth);
  }

  function pick(day: string) {
    if (!allowed(day)) return;
    cursor = day;
    if (!range) {
      onpick?.(day);
      return;
    }
    if (!pending) {
      pending = day;
      hover = '';
      return;
    }
    const [a, b] = pending <= day ? [pending, day] : [day, pending];
    pending = '';
    hover = '';
    onrange?.(a, b);
  }

  function onkeydown(e: KeyboardEvent) {
    if (e.altKey || e.ctrlKey || e.metaKey) return;
    let to = '';
    switch (e.key) {
      case 'ArrowLeft': to = addDays(cursor, -1); break;
      case 'ArrowRight': to = addDays(cursor, 1); break;
      case 'ArrowUp': to = addDays(cursor, -7); break;
      case 'ArrowDown': to = addDays(cursor, 7); break;
      case 'PageUp': to = addMonths(cursor, e.shiftKey ? -12 : -1); break;
      case 'PageDown': to = addMonths(cursor, e.shiftKey ? 12 : 1); break;
      case 'Home': to = weekStart(cursor); break;
      case 'End': to = weekEnd(cursor); break;
      case 'Enter':
      case ' ':
        e.preventDefault();
        pick(cursor);
        return;
      default:
        return;
    }
    e.preventDefault();
    void moveTo(to);
  }

  function setRange(on: boolean) {
    range = on;
    pending = '';
    hover = '';
  }

  function cellClass(day: string): string {
    let c = 'day';
    if (day.slice(0, 7) !== cursor.slice(0, 7)) c += ' out';
    if (day === today) c += ' today';
    if (!allowed(day)) c += ' off';
    const r = shown;
    if (r && day >= r[0] && day <= r[1]) {
      if (day === r[0] || day === r[1]) c += ' picked';
      else c += ' between';
      if (r[0] !== r[1]) {
        if (day === r[0]) c += ' first';
        if (day === r[1]) c += ' last';
      }
    }
    return c;
  }
</script>

<div class="dp">
  <div class="head">
    <span class="title" id="{uid}-t">{title ?? (range ? 'Pick a range' : 'Pick a date')}</span>
    {#if rangeToggle}
      <label class="ui-check rng">
        <input class="ui-switch" type="checkbox" checked={range} onchange={(e) => setRange(e.currentTarget.checked)} />Range
      </label>
    {/if}
  </div>

  <div class="nav ui-compact">
    <select class="ui-input yr" aria-label="Year" value={viewYear} onchange={(e) => setYear(+e.currentTarget.value)}>
      {#each years as y (y)}<option value={y}>{y}</option>{/each}
    </select>
    <select class="ui-input mo" aria-label="Month" value={viewMonth} onchange={(e) => setMonth(+e.currentTarget.value)}>
      {#each MONTHS as name, i (name)}<option value={i + 1} disabled={!monthOpen(viewYear, i + 1)}>{name}</option>{/each}
    </select>
    <button type="button" class="ui-icon step" aria-label="Previous month" title={canPrev ? `${MONTHS[+prev.slice(5, 7) - 1]} ${+prev.slice(0, 4)}` : undefined} disabled={!canPrev} onclick={() => moveTo(prev, false)}>
      <Icon name="chevron-left" size={16} />
    </button>
    <button type="button" class="ui-icon step" aria-label="Next month" title={canNext ? `${MONTHS[+next.slice(5, 7) - 1]} ${+next.slice(0, 4)}` : undefined} disabled={!canNext} onclick={() => moveTo(next, false)}>
      <Icon name="chevron-right" size={16} />
    </button>
  </div>

  <!-- Leaving the grid drops the previewed end, not each cell: the gaps between cells would flicker it. -->
  <span class="sr-only" id="{uid}-m" aria-live="polite">{MONTHS[viewMonth - 1]} {viewYear}</span>
  <div class="grid" role="grid" aria-labelledby="{uid}-m" tabindex="-1" bind:this={grid} {onkeydown} onmouseleave={() => (hover = '')}>
    <div class="row" role="row">
      {#each WEEKDAYS as w (w.short)}<span class="dow" role="columnheader" aria-label={w.long}>{w.short}</span>{/each}
    </div>
    {#each weeks as week (week[0])}
      <div class="row" role="row">
        {#each week as day (day)}
          <button
            type="button"
            role="gridcell"
            class={cellClass(day)}
            data-day={day}
            tabindex={day === cursor ? 0 : -1}
            aria-label={dayName(day)}
            aria-selected={!!shown && day >= shown[0] && day <= shown[1]}
            aria-disabled={!allowed(day) || undefined}
            aria-current={day === today ? 'date' : undefined}
            onclick={() => pick(day)}
            onmouseenter={() => { if (pending && allowed(day)) hover = day; }}
          >{+day.slice(8)}</button>
        {/each}
      </div>
    {/each}
  </div>

  {#if range}
    <div class="readout ui-num" aria-live="polite">
      <span class:none={!readout.first}>{readout.first ? readout.first.replaceAll('-', '/') : 'First day'}</span>
      <Icon name="arrow-right" size={14} />
      <span class:none={!readout.last}>{readout.last ? readout.last.replaceAll('-', '/') : 'Last day'}</span>
    </div>
  {/if}
</div>

<style>
  .dp { display: grid; gap: 8px; }
  .head { display: flex; align-items: center; justify-content: space-between; gap: 8px; min-height: 24px; }
  .title { font-size: var(--t-fine); font-weight: 600; color: var(--text); }
  .rng { min-height: 0; gap: 6px; font-size: var(--t-fine); color: var(--muted); }
  .rng .ui-switch { height: 24px; }
  .nav { display: flex; align-items: center; gap: 6px; }
  .nav .ui-input { width: auto; font-size: var(--t-fine); }
  .nav .yr { flex: 0 0 auto; padding-right: 28px; background-position: right 8px center; }
  .nav .mo { flex: 1 1 auto; min-width: 0; padding-right: 28px; background-position: right 8px center; }
  .step { flex: none; width: var(--ctl-h); height: var(--ctl-h); }
  .step:disabled { opacity: .35; cursor: not-allowed; }

  .grid { display: grid; gap: 2px; outline: none; }
  .row { display: grid; grid-template-columns: repeat(7, minmax(0, 1fr)); gap: 2px; }
  .dow { display: grid; place-items: center; height: 24px; font-size: var(--text-label); font-weight: 600; letter-spacing: .06em; text-transform: uppercase; color: var(--dim); }
  .day { position: relative; display: grid; place-items: center; height: 32px; padding: 0; border: 0; border-radius: var(--radius);
    background: none; color: var(--text); font: inherit; font-size: var(--t-fine); font-variant-numeric: tabular-nums; cursor: pointer;
    transition: background-color var(--fast), color var(--fast); }
  :global(html[data-input='touch']) .day { height: 40px; }
  @media (hover: hover) { .day:hover:not(.off):not(.picked) { background: var(--surface-hover); } }
  .day:focus-visible { outline: 2px solid var(--focus-ring); outline-offset: -2px; z-index: 1; }
  .day.out { color: var(--dim); }
  /* Today: an even ring all the way round (never a bar or an underline). */
  .day.today { box-shadow: inset 0 0 0 1px var(--muted); }
  .day.between { background: var(--accent-dim); color: var(--accent-text); }
  .day.picked { background: var(--accent); color: var(--accent-ink); font-weight: 600; }
  .day.picked.today { box-shadow: inset 0 0 0 1px var(--accent-ink); }
  .day.off { color: var(--dim); opacity: .45; cursor: not-allowed; }
  .readout { display: flex; align-items: center; justify-content: center; gap: 8px; min-height: 24px; font-size: var(--t-fine); color: var(--text); }
  .readout :global(svg) { color: var(--muted); }
  .readout .none { color: var(--dim); }
  @media (prefers-reduced-motion: reduce) { :global(html:not([data-motion='full'])) .day { transition: none; } }
  :global(html[data-motion='reduce']) .day { transition: none; }
  @media (forced-colors: active) {
    .day.picked { background: Highlight; color: HighlightText; }
    .day.between { outline: 1px solid Highlight; outline-offset: -1px; }
  }
</style>
