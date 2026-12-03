<script lang="ts">
  // The offer for someone without a paid subscription: Monthly or Yearly (the yearly one says what
  // it saves), the price, what a subscription gives, and Subscribe. The plans shown are the ones the
  // API lists (set up in Polar); with one, there is no choice to make.
  import Icon from '$lib/components/Icon.svelte';
  import Segmented from '$lib/components/Segmented.svelte';
  import type { PlanOffer, SubscriptionPlan } from '$lib/queries';
  import { offerPrice, yearlyDeal } from './hub';

  type Props = {
    offers: PlanOffer[];
    /** Opening the payment, or waiting for it: the button is locked. */
    busy?: boolean;
    /** A sentence under the benefits (what happens to gifted time, say). */
    note?: string | null;
    onsubscribe: (plan: SubscriptionPlan) => void;
  };
  let { offers, busy = false, note = null, onsubscribe }: Props = $props();

  let chosen = $state<SubscriptionPlan>('YEARLY');
  const plan = $derived(offers.some((o) => o.plan === chosen) ? chosen : (offers[0]?.plan ?? 'MONTHLY'));
  const offer = $derived(offers.find((o) => o.plan === plan) ?? null);
  const deal = $derived(yearlyDeal(offers));
  const every = $derived(plan === 'YEARLY' ? 'a year' : 'a month');

  const BENEFITS = ['A larger personal emote set', 'A profile picture', 'Subscriber cosmetics: a badge and paint each month, more as the months add up'];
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
  <p class="price"><span class="amount ui-num">{offerPrice(offer)}</span>{#if offer && offer.priceCents > 0}<span class="per"> {every}</span>{/if}</p>
  {#if plan === 'YEARLY' && deal}<p class="deal">{deal}</p>{/if}
  <p class="ui-hint">Renews until you cancel it. Cancel any time; you keep what you paid for.</p>
  <ul class="benefits" aria-label="What you get">
    {#each BENEFITS as b (b)}<li><Icon name="check" size={15} stroke={2.2} />{b}</li>{/each}
  </ul>
  {#if note}<p class="ui-hint">{note}</p>{/if}
  <div class="acts">
    <button class="ui-btn primary" type="button" disabled={busy || !offer} onclick={() => onsubscribe(plan)}>{busy ? 'Opening…' : plan === 'YEARLY' ? 'Subscribe yearly' : 'Subscribe monthly'}</button>
  </div>
</div>

<style>
  .offer { display: grid; justify-items: start; gap: 10px; }
  p { margin: 0; }
  .price { display: flex; align-items: baseline; gap: 4px; }
  .amount { font-size: var(--t-figure); font-weight: 700; letter-spacing: -.02em; }
  .per { font-size: var(--t-small); color: var(--muted); }
  .deal { font-size: var(--t-small); font-weight: 600; color: var(--accent-text); }
  .benefits { list-style: none; margin: 4px 0 0; padding: 0; display: grid; gap: 6px; font-size: var(--t-small); }
  .benefits li { display: flex; align-items: flex-start; gap: 8px; }
  .benefits :global(svg) { flex: none; margin-top: 2px; color: var(--accent-text); }
  .acts { margin-top: 4px; }
</style>
