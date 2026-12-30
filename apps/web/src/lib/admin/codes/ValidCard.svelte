<script lang="ts">
  import { slide } from 'svelte/transition';
  import DateInput from '$lib/components/DateInput.svelte';
  import { zoneLabel } from '$lib/admin/zone';
  import { toLocalInput } from '$lib/format';
  import type { CreatorProblems } from './creator-problems';
  import { fold, reveal } from './creator';
  import Picks from './Picks.svelte';

  const EXPIRY = [
    { value: '1', label: '1 day' },
    { value: '7', label: '7 days' },
    { value: '30', label: '30 days' },
    { value: 'month', label: 'Month end' },
  ];

  let { startsOn = $bindable(), starts = $bindable(), expiresOn = $bindable(), expires = $bindable(), expiryPick = $bindable(), errors }: {
    startsOn: boolean;
    starts: string;
    expiresOn: boolean;
    expires: string;
    expiryPick: string;
    errors: CreatorProblems;
  } = $props();

  function pickExpiry(v: string) {
    expiryPick = v;
    const from = startsOn && starts ? new Date(starts) : new Date();
    const d = new Date(from);
    if (v === 'month') {
      d.setMonth(d.getMonth() + 1, 0);
      d.setHours(23, 59, 0, 0);
    } else d.setDate(d.getDate() + Number(v));
    expires = toLocalInput(d);
  }
</script>

<section class="fc" aria-labelledby="cc-valid-h">
  <div class="fc-h">
    <h3 id="cc-valid-h">When it works</h3>
    <span class="fact" id="cc-zone">{zoneLabel()}</span>
  </div>
  <div class="fc-b">
    <div class="sub">
      <label class="ui-check"><input type="checkbox" bind:checked={startsOn} onchange={(e) => reveal(e, 'cc-starts')} />Starts later</label>
      {#if startsOn}
        <div class="ln" transition:slide={fold()}>
          <DateInput id="cc-starts" class="ui-input when" type="datetime-local" bind:value={starts} aria-label="Starts" aria-describedby="cc-zone" aria-invalid={errors.starts ? 'true' : undefined} />
        </div>
        {#if errors.starts}<p class="ui-error">{errors.starts}</p>{/if}
      {/if}
    </div>
    <div class="sub">
      <label class="ui-check"><input type="checkbox" bind:checked={expiresOn} onchange={(e) => reveal(e, 'cc-expires')} />Expires</label>
      {#if expiresOn}
        <div class="ln" transition:slide={fold()}>
          <DateInput id="cc-expires" class="ui-input when" type="datetime-local" bind:value={expires} oninput={() => (expiryPick = '')} aria-label="Expires" aria-describedby="cc-zone" aria-invalid={errors.expires ? 'true' : undefined} />
          <Picks values={EXPIRY} current={expiryPick} set={pickExpiry} label="Expire after" />
        </div>
        {#if errors.expires}<p class="ui-error">{errors.expires}</p>{/if}
      {/if}
    </div>
  </div>
</section>

<style>
  .fc { min-width: 0; margin: 0; border: 1px solid var(--border); border-radius: var(--radius-card); background: var(--surface); }
  .fc-h { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 4px 12px; min-height: calc(var(--ctl-h) + 8px); padding: 0 12px; border-bottom: 1px solid var(--border); }
  .fc-h h3 { margin: 0; font-size: var(--t-small); font-weight: 600; line-height: 1.4; }
  .fact { font-size: var(--t-fine); color: var(--muted); }
  .fc-b { display: grid; gap: 14px; padding: 12px; min-width: 0; }
  .sub { display: grid; align-content: start; gap: 6px; min-width: 0; }
  .ln { display: flex; flex-wrap: wrap; align-items: center; gap: 8px; min-width: 0; }
  .ln :global(.when) { width: auto; flex: 0 1 240px; }
  .ui-check { font-size: var(--t-small); min-height: 32px; }
  .ui-error { margin: 0; }
</style>
