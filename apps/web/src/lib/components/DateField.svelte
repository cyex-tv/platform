<script lang="ts">
  // A day filter as a button in the cyex format (2026/11/20) that opens a small popover with the
  // calendar (DatePicker) and Clear: picking a day applies it. The value is `YYYY-MM-DD`, or empty
  // for "any".
  import { tick } from 'svelte';
  import { dayLabel } from '$lib/admin/audit';
  import DatePicker from './DatePicker.svelte';
  import Icon from './Icon.svelte';
  import Popover from './Popover.svelte';

  type Props = { label: string; value: string; onchange: (day: string) => void };
  let { label, value, onchange }: Props = $props();

  let open = $state(false);
  let picker = $state<ReturnType<typeof DatePicker>>();

  // Opening puts focus on the calendar's day (the picked one, or today), not on the year select.
  $effect(() => {
    if (open) void tick().then(() => picker?.focus());
  });

  function pick(day: string) {
    open = false;
    onchange(day);
  }
</script>

<div class="df">
  <span class="ui-label">{label}</span>
  <Popover label={`Select ${label.toLowerCase()} date`} width="292px" focusOnOpen={false} bind:open>
    {#snippet trigger(props)}
      <button class="ui-btn secondary date" type="button" {...props} aria-label="{label}: {dayLabel(value) || 'any date'}">
        <Icon name="calendar" size={14} /><span class="ui-num" class:none={!value}>{dayLabel(value) || 'Any date'}</span>
      </button>
    {/snippet}
    <div class="pop">
      <DatePicker bind:this={picker} {value} title="{label} date" onpick={pick} />
      <div class="acts">
        <button class="ui-btn ghost small" type="button" disabled={!value} onclick={() => pick('')}>Clear</button>
      </div>
    </div>
  </Popover>
</div>

<style>
  .df { display: grid; gap: 4px; }
  /* The same field as the filter row's inputs: height, Geist at the toolbar size and weight, field edge, dim placeholder. */
  .df .date.ui-btn { height: var(--ctl-h, 36px); min-height: var(--ctl-h, 36px); justify-content: flex-start; gap: 8px; width: 100%; padding: 0 12px;
    background: var(--surface); border-color: var(--field-border); color: var(--text); font-size: var(--t-small); font-weight: 400; letter-spacing: 0; }
  @media (hover: hover) { .df .date.ui-btn:hover { background: var(--surface); border-color: var(--muted); } }
  :global(html[data-input='touch']) .df .date.ui-btn { font-size: 16px; }
  .date :global(svg) { color: var(--muted); }
  .date .ui-num { line-height: 1; font-family: inherit; font-size: inherit; }
  .none { color: var(--dim); }
  .pop { display: grid; gap: 10px; padding: 4px; }
  .acts { display: flex; justify-content: flex-end; gap: 8px; padding-top: 10px; border-top: 1px solid var(--border); }
</style>
