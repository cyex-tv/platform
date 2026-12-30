<script lang="ts">
  // Who can redeem: how many people per code, and, only when there are several codes, how many of them one
  // account can take and how often they can be redeemed together.
  import { slide } from 'svelte/transition';
  import { isUnlimited, USES_MAX } from '$lib/admin/shop-codes';
  import { count } from '$lib/format';
  import type { CreatorProblems } from './creator-problems';
  import { fold, num, reveal } from './creator';
  import Picks from './Picks.svelte';

  const PICKS = [...[1, 10, 100].map((n) => ({ value: String(n), label: count(n) })), { value: String(USES_MAX), label: 'Unlimited' }];

  let { single, uses = $bindable(), maxOn = $bindable(), maxUses = $bindable(), perOn = $bindable(), perAccount = $bindable(), errors }: {
    /** One code only, so there is nothing to limit across codes. */
    single: boolean;
    uses: string;
    maxOn: boolean;
    maxUses: string;
    perOn: boolean;
    perAccount: string;
    errors: CreatorProblems;
  } = $props();

  const question = $derived(single ? 'How many people can redeem it?' : 'How many people can redeem each code?');
</script>

<section class="fc" aria-labelledby="cc-who-h">
  <div class="fc-h">
    <h3 id="cc-who-h">Who can redeem it</h3>
  </div>
  <div class="fc-b">
    <div class="sub">
      <label class="q" for="cc-uses">{question}</label>
      <div class="ln">
        <input id="cc-uses" class="ui-input num" inputmode="numeric" autocomplete="off" placeholder="Unlimited" value={isUnlimited(num(uses)) ? '' : uses} oninput={(e) => (uses = e.currentTarget.value)} aria-describedby="cc-uses-h" aria-invalid={errors.uses ? 'true' : undefined} />
        <Picks values={PICKS} current={String(num(uses))} set={(v) => (uses = v)} label="People per code" />
      </div>
      <p class="h" id="cc-uses-h">{single ? 'Each account can redeem it once.' : 'Each account can redeem the same code once.'}</p>
      {#if errors.uses}<p class="ui-error">{errors.uses}</p>{/if}
    </div>
    {#if !single}
      <div class="sub" transition:slide={fold()}>
        <label class="ui-check"><input type="checkbox" bind:checked={perOn} onchange={(e) => reveal(e, 'cc-per')} />Limit how many of these codes one account can redeem</label>
        {#if perOn}
          <div class="ln" transition:slide={fold()}>
            <input id="cc-per" class="ui-input num" inputmode="numeric" autocomplete="off" bind:value={perAccount} aria-label="Codes per account" aria-invalid={errors.perAccount ? 'true' : undefined} />
            <span class="unit">{num(perAccount) === 1 ? 'code' : 'codes'} per account</span>
          </div>
          {#if errors.perAccount}<p class="ui-error">{errors.perAccount}</p>{/if}
        {/if}
      </div>
      <div class="sub" transition:slide={fold()}>
        <label class="ui-check"><input type="checkbox" bind:checked={maxOn} onchange={(e) => reveal(e, 'cc-max')} />Stop all codes after a total number of redeems</label>
        {#if maxOn}
          <div class="ln" transition:slide={fold()}>
            <input id="cc-max" class="ui-input num" inputmode="numeric" autocomplete="off" placeholder="50" bind:value={maxUses} aria-label="Total redeems" aria-invalid={errors.maxUses ? 'true' : undefined} />
            <span class="unit">redeems in total</span>
          </div>
          {#if errors.maxUses}<p class="ui-error">{errors.maxUses}</p>{/if}
        {/if}
      </div>
    {/if}
  </div>
</section>

<style>
  .fc { min-width: 0; margin: 0; border: 1px solid var(--border); border-radius: var(--radius-card); background: var(--surface); }
  .fc-h { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 4px 12px; min-height: calc(var(--ctl-h) + 8px); padding: 0 12px; border-bottom: 1px solid var(--border); }
  .fc-h h3 { margin: 0; font-size: var(--t-small); font-weight: 600; line-height: 1.4; }
  .fc-b { display: grid; gap: 14px; padding: 12px; min-width: 0; }
  .sub { display: grid; align-content: start; gap: 6px; min-width: 0; }
  .q { font-size: var(--t-small); line-height: 1.4; }
  .ln { display: flex; flex-wrap: wrap; align-items: center; gap: 8px; min-width: 0; }
  .h { margin: 0; font-size: var(--t-fine); line-height: 1.45; color: var(--muted); }
  .unit { font-size: var(--t-small); color: var(--muted); }
  .num { width: 104px; flex: none; font-variant-numeric: tabular-nums; }
  .ui-check { font-size: var(--t-small); min-height: 32px; }
  .ui-error { margin: 0; }
</style>
