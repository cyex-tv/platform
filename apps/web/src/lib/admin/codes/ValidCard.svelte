<script lang="ts">
  import { slide } from 'svelte/transition';
  import DateInput from '$lib/components/DateInput.svelte';
  import { zoneLabel } from '$lib/admin/zone';
  import { count, toLocalInput } from '$lib/format';
  import type { CreatorProblems } from './creator-problems';
  import { fold, num, reveal } from './creator';
  import Picks from './Picks.svelte';

  const USE_PICKS = [1, 10, 100];
  const EXPIRY = [
    { value: '1', label: '1 day' },
    { value: '7', label: '7 days' },
    { value: '30', label: '30 days' },
    { value: 'month', label: 'Month end' },
  ];

  let { startsOn = $bindable(), starts = $bindable(), expiresOn = $bindable(), expires = $bindable(), expiryPick = $bindable(), uses = $bindable(), maxOn = $bindable(), maxUses = $bindable(), perOn = $bindable(), perAccount = $bindable(), errors }: {
    startsOn: boolean;
    starts: string;
    expiresOn: boolean;
    expires: string;
    expiryPick: string;
    uses: string;
    maxOn: boolean;
    maxUses: string;
    perOn: boolean;
    perAccount: string;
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
    <h3 id="cc-valid-h">Valid</h3>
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
    <div class="sub">
      <span class="cap" id="cc-uses-l">Uses per code</span>
      <div class="ln">
        <input id="cc-uses" class="ui-input num" inputmode="numeric" autocomplete="off" bind:value={uses} aria-labelledby="cc-uses-l" aria-describedby="cc-uses-h" aria-invalid={errors.uses ? 'true' : undefined} />
        <Picks values={USE_PICKS.map((n) => ({ value: String(n), label: count(n) }))} current={String(num(uses))} set={(v) => (uses = v)} label="Uses per code" />
      </div>
      <p class="h" id="cc-uses-h">Each account can redeem a code once.</p>
      {#if errors.uses}<p class="ui-error">{errors.uses}</p>{/if}
    </div>
    <div class="sub">
      <label class="ui-check"><input type="checkbox" bind:checked={maxOn} onchange={(e) => reveal(e, 'cc-max')} />Limit uses over all codes to</label>
      {#if maxOn}
        <div class="ln" transition:slide={fold()}>
          <input id="cc-max" class="ui-input num" inputmode="numeric" autocomplete="off" placeholder="50" bind:value={maxUses} aria-label="Total uses" aria-invalid={errors.maxUses ? 'true' : undefined} />
          <span class="unit">uses</span>
        </div>
        {#if errors.maxUses}<p class="ui-error">{errors.maxUses}</p>{/if}
      {/if}
    </div>
    <div class="sub">
      <label class="ui-check"><input type="checkbox" bind:checked={perOn} onchange={(e) => reveal(e, 'cc-per')} />Limit codes per account to</label>
      {#if perOn}
        <div class="ln" transition:slide={fold()}>
          <input id="cc-per" class="ui-input num" inputmode="numeric" autocomplete="off" bind:value={perAccount} aria-label="Codes per account" aria-invalid={errors.perAccount ? 'true' : undefined} />
          <span class="unit">{num(perAccount) === 1 ? 'code' : 'codes'} of this batch</span>
        </div>
        {#if errors.perAccount}<p class="ui-error">{errors.perAccount}</p>{/if}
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
  .cap { font-size: var(--text-label); font-weight: 700; letter-spacing: .06em; line-height: 1.4; text-transform: uppercase; color: var(--dim); }
  .ln { display: flex; flex-wrap: wrap; align-items: center; gap: 8px; min-width: 0; }
  .h { margin: 0; font-size: var(--t-fine); line-height: 1.45; color: var(--muted); }
  .unit { font-size: var(--t-small); color: var(--muted); }
  .num { width: 88px; flex: none; font-variant-numeric: tabular-nums; }
  .ln :global(.when) { width: auto; flex: 0 1 240px; }
  .ui-check { font-size: var(--t-small); min-height: 32px; }
  .ui-error { margin: 0; }
</style>
