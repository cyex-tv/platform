<script lang="ts">
  // The offer for someone without a paid subscription: Monthly or Yearly (the yearly one says what
  // it saves), the price, and Subscribe (the page shows what a subscription gives). The plans shown are the ones the
  // API lists (set up in Polar); with one, there is no choice to make.
  import type { Snippet } from 'svelte';
  import Segmented from '$lib/components/Segmented.svelte';
  import type { PlanOffer, SubscriptionPlan } from '$lib/queries';
  import { hasPrice, offerPrice, yearlyDeal } from './hub';

  type Props = {
    offers: PlanOffer[];
    /** Opening the payment, or waiting for it: the button is locked. */
    busy?: boolean;
    /** A sentence above the button (what happens to gifted time, say). */
    note?: string | null;
    /** Subscribed before: the button says so. */
    again?: boolean;
    onsubscribe: (plan: SubscriptionPlan) => void;
    /** More buttons beside Subscribe. */
    children?: Snippet;
  };
  let { offers, busy = false, note = null, again = false, onsubscribe, children }: Props = $props();

  let chosen = $state<SubscriptionPlan>('MONTHLY');
  const plan = $derived(offers.some((o) => o.plan === chosen) ? chosen : (offers[0]?.plan ?? 'MONTHLY'));
  const offer = $derived(offers.find((o) => o.plan === plan) ?? null);
  const deal = $derived(yearlyDeal(offers));
  const every = $derived(plan === 'YEARLY' ? 'a year' : 'a month');

</script>

<div class="offer">
  {#if offers.length > 1}
    <Segmented
      label="Plan"
      value={plan}
      onchange={(v) => (chosen = v)}
      options={offers.map((o) => ({ value: o.plan, label: o.plan === 'YEARLY' ? 'Yearly' : 'Monthly' }))}
    />
  {/if}
  <p class="price"><span class="amount ui-num">{offerPrice(offer)}</span>{#if hasPrice(offer)}<span class="per"> {every}</span>{/if}</p>
  {#if deal}<p class="deal" class:off={plan !== 'YEARLY'} aria-hidden={plan !== 'YEARLY'}>{deal}</p>{/if}
  <p class="ui-hint">Renews until you cancel it. Cancel any time; you keep what you paid for. Our <a href="/terms#shop" target="_blank" rel="noopener">terms</a> apply.</p>
  {#if note}<p class="ui-hint">{note}</p>{/if}
  <div class="acts">
    <button class="ui-btn primary" type="button" disabled={busy || !offer} onclick={() => onsubscribe(plan)}>{busy ? 'Opening…' : `${again ? 'Resubscribe' : 'Subscribe'} ${plan === 'YEARLY' ? 'yearly' : 'monthly'}`}</button>
    {@render children?.()}
  </div>
</div>

<style>
  .offer { display: grid; justify-items: start; gap: 10px; }
  p { margin: 0; }
  .price { display: flex; align-items: baseline; gap: 4px; }
  .amount { font-size: var(--t-figure); font-weight: 700; letter-spacing: -.02em; }
  .per { font-size: var(--t-small); color: var(--muted); }
  .deal { font-size: var(--t-small); font-weight: 600; color: var(--accent-text); }
  /* Its line is always kept, so switching the plan moves nothing. */
  .deal.off { visibility: hidden; }
  .acts { display: flex; flex-wrap: wrap; gap: 8px; margin-top: 4px; }
</style>
