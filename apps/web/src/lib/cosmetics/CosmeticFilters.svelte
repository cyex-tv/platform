<script lang="ts">
  // The filter menu of one cosmetics list (filters.ts): an icon button beside the search that opens
  // a panel (a sheet on phones) with the colours the list has, the month it was released in, a
  // timeframe that replaces the month once switched on, and "animated only". Every change applies
  // at once; the button counts how many of the three are set.
  import IconButton from '$lib/components/IconButton.svelte';
  import Popover from '$lib/components/Popover.svelte';
  import { dayOf, rangeProblem, readDay, slashDay } from '$lib/profile/range';
  import { HUES, NO_FILTER, countOf, monthLabel, toggled, type Filter, type Hue } from './filters';

  type Props = {
    /** What is filtered, for the names ("badges", "paints"). */
    what: string;
    filter: Filter;
    onchange: (next: Filter) => void;
    /** The colour families the list has; none (badges) leaves the colours out. */
    hues: readonly Hue[];
    /** The months (`YYYY-MM`) the list was released in, newest first. */
    months: readonly string[];
    /** How many of the list pass, and how many there are. */
    shown: number;
    total: number;
  };
  let { what, filter, onchange, hues, months, shown, total }: Props = $props();

  const uid = $props.id();
  const set = $derived(countOf(filter));
  const swatches = $derived(HUES.filter((h) => hues.includes(h.id) || filter.hues.has(h.id)));

  let from = $state('');
  let to = $state('');
  let problem = $state('');
  // The fields follow the filter (a reset empties them).
  $effect(() => {
    from = filter.range.from ? slashDay(filter.range.from) : '';
    to = filter.range.to ? slashDay(filter.range.to) : '';
    problem = '';
  });

  /** A date field was left or Enter pressed: both ends are read, and used when they make a range. */
  function dates() {
    const a = readDay(from);
    const b = readDay(to);
    if ('problem' in a || 'problem' in b) {
      problem = 'problem' in a ? `From: ${a.problem}` : `To: ${(b as { problem: string }).problem}`;
      return;
    }
    const range = { from: a.day, to: b.day };
    problem = rangeProblem(range) ?? '';
    if (!problem) onchange({ ...filter, range });
  }
</script>

<Popover label="Filter {what}" align="end" width="288px" sheet>
  {#snippet trigger(props)}
    <span class="trig">
      <IconButton icon="sliders" size="s" variant="outline" label={set ? `Filter ${what} (${set} set)` : `Filter ${what}`} {...props} />
      {#if set}<span class="count ui-num" aria-hidden="true">{set}</span>{/if}
    </span>
  {/snippet}
  <div class="menu">
    {#if swatches.length}
      <div class="sec" role="group" aria-labelledby="{uid}-c">
        <p class="name" id="{uid}-c">Colour</p>
        <div class="inks">
          {#each swatches as h (h.id)}
            <button type="button" class="sw" title={h.label} aria-label={h.label} aria-pressed={filter.hues.has(h.id)}
              onclick={() => onchange({ ...filter, hues: toggled(filter.hues, h.id) })}>
              <span class="ink" style="background: {h.swatch}"></span>
            </button>
          {/each}
        </div>
      </div>
    {/if}
    <div class="sec" role="group" aria-labelledby="{uid}-r">
      <p class="name" id="{uid}-r">Released</p>
      {#if !filter.timeframe}
        <select class="ui-input" aria-label="Release month" value={filter.month} onchange={(e) => onchange({ ...filter, month: e.currentTarget.value })}>
          <option value="">Any month</option>
          {#each months as m (m)}<option value={m}>{monthLabel(m)}</option>{/each}
        </select>
      {/if}
      <label class="line">
        <span>Timeframe</span>
        <input class="ui-switch" type="checkbox" role="switch" checked={filter.timeframe} onchange={(e) => onchange({ ...filter, timeframe: e.currentTarget.checked })} />
      </label>
      {#if filter.timeframe}
        <div class="row">
          <label for="{uid}-f">From</label>
          <input id="{uid}-f" class="ui-input" type="text" inputmode="numeric" placeholder="2026/11/01" autocomplete="off" spellcheck="false" bind:value={from} onchange={dates}
            aria-invalid={!!problem} aria-describedby={problem ? `${uid}-p` : undefined} />
        </div>
        <div class="row">
          <label for="{uid}-t">To</label>
          <input id="{uid}-t" class="ui-input" type="text" inputmode="numeric" placeholder={slashDay(dayOf(new Date()))} autocomplete="off" spellcheck="false" bind:value={to} onchange={dates}
            aria-invalid={!!problem} aria-describedby={problem ? `${uid}-p` : undefined} />
        </div>
        {#if problem}<p class="problem" id="{uid}-p" role="alert">{problem}</p>{/if}
      {/if}
    </div>
    <div class="sec">
      <label class="ui-check"><input type="checkbox" checked={filter.animated} onchange={(e) => onchange({ ...filter, animated: e.currentTarget.checked })} /> <span>Animated only</span></label>
    </div>
  </div>
  {#snippet footer()}
    <span class="n ui-num" aria-live="polite">{shown} of {total}</span>
    <button class="ui-btn secondary" type="button" disabled={!set && !filter.timeframe} onclick={() => onchange(NO_FILTER)}>Reset</button>
  {/snippet}
</Popover>

<style>
  .trig { position: relative; display: inline-flex; }
  /* How many filters are set, on the button's corner. */
  .count { position: absolute; top: -6px; right: -6px; display: grid; place-items: center; min-width: 16px; height: 16px; padding: 0 4px;
    border-radius: var(--radius-pill); background: var(--text); color: var(--bg); font-size: 11px; font-weight: 700; line-height: 1; pointer-events: none; }
  .menu { display: grid; padding: 4px 12px; }
  .sec { display: grid; gap: 8px; padding: 12px 0; }
  .sec + .sec { border-top: 1px solid var(--border); }
  .name { margin: 0; font-size: var(--t-label, .7rem); font-weight: 600; letter-spacing: .06em; text-transform: uppercase; color: var(--muted); }
  .inks { display: flex; flex-wrap: wrap; gap: 4px; margin: 0 -3px; }
  /* A swatch: a square of the colour in a 32px button; on, it gets a ring in the text colour. */
  .sw { position: relative; display: inline-grid; place-items: center; width: 32px; height: 32px; padding: 0; border: 0; border-radius: var(--radius); background: none; cursor: pointer; }
  .ink { width: 22px; height: 22px; border-radius: var(--radius); box-shadow: inset 0 0 0 1px var(--border-strong); transition: transform var(--fast); }
  .sw[aria-pressed='true'] .ink { box-shadow: 0 0 0 2px var(--surface), 0 0 0 4px var(--text); transform: scale(.8); }
  .sw:active { opacity: .6; transition: none; }
  .sw:focus-visible { outline: 2px solid var(--focus-ring); outline-offset: -2px; }
  .line { display: flex; align-items: center; justify-content: space-between; gap: 12px; min-height: 32px; font-size: var(--t-small); cursor: pointer; }
  .line .ui-switch { --ctl-h: var(--ctl-s); }
  .row { display: grid; grid-template-columns: 44px 1fr; align-items: center; gap: 8px; }
  .row label { font-size: var(--t-fine); color: var(--muted); }
  .problem { margin: 0; font-size: var(--t-fine); color: var(--red); }
  .sec .ui-check { min-height: 32px; font-size: var(--t-small); }
  .n { margin-right: auto; font-size: var(--t-fine); color: var(--dim); }
  :global(html[data-input='touch']) .line .ui-switch { --ctl-h: 44px; }
  :global(html[data-input='touch']) .sw { width: 44px; height: 44px; }
  @media (max-width: 719.98px) {
    .row input, .sec select { font-size: 16px; min-height: 44px; }
    .line, .sec .ui-check { min-height: 44px; }
  }
  @media (forced-colors: active) {
    .ink { forced-color-adjust: none; }
    .sw[aria-pressed='true'] { outline: 1px solid Highlight; outline-offset: -2px; }
  }
  @media (prefers-reduced-motion: reduce) { :global(html:not([data-motion='full'])) .ink { transition: none; } }
</style>
