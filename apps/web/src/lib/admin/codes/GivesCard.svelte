<script lang="ts">
  import { tick } from 'svelte';
  import { slide } from 'svelte/transition';
  import { daysText } from '$lib/admin/shop-codes';
  import Icon from '$lib/components/Icon.svelte';
  import IconButton from '$lib/components/IconButton.svelte';
  import type { Catalog } from '$lib/cosmetics/store.svelte';
  import { clean } from '$lib/format';
  import CosmeticsPick from '$lib/shop/CosmeticsPick.svelte';
  import type { CreatorProblems } from './creator-problems';
  import { fold, KINDS, reveal, type Kind } from './creator';
  import Picks from './Picks.svelte';

  const DAY_PICKS = [7, 30, 90];

  let { rows = $bindable(), days = $bindable(), renew = $bindable(), skip = $bindable(), itemId = $bindable(), badgeIds = $bindable(), paintIds = $bindable(), eventIds = $bindable(), checkout = $bindable(), priceId = $bindable(), catalog, itemChoices, eventChoices, canSkip, errors, trial, skipNow }: {
    rows: Kind[];
    days: string;
    renew: boolean;
    skip: boolean;
    itemId: string;
    badgeIds: string[];
    paintIds: string[];
    eventIds: string[];
    checkout: boolean;
    priceId: string;
    catalog: Catalog | null;
    itemChoices: { id: string; name: string }[];
    eventChoices: { id: string; title: string }[];
    canSkip: boolean;
    errors: CreatorProblems;
    trial: boolean;
    skipNow: boolean;
  } = $props();
  let root = $state<HTMLElement>();

  // ---- gives
  const available = $derived(KINDS.filter((k) => !rows.includes(k.kind) && (k.kind !== 'item' || itemChoices.length) && (k.kind !== 'events' || eventChoices.length) && (k.kind !== 'cosmetics' || catalog)));
  async function addRow(kind: Kind) {
    rows = [...rows, kind];
    await tick();
    root?.querySelector<HTMLElement>(`[data-row="${kind}"] input, [data-row="${kind}"] select`)?.focus();
  }
  async function removeRow(kind: Kind) {
    rows = rows.filter((k) => k !== kind);
    if (kind === 'days') {
      days = '';
      skip = false;
      renew = true;
    }
    if (kind === 'item') itemId = '';
    if (kind === 'cosmetics') {
      badgeIds = [];
      paintIds = [];
    }
    if (kind === 'events') eventIds = [];
    await tick();
    root?.querySelector<HTMLElement>('.add button')?.focus();
  }
  const labelOf = (k: Kind) => KINDS.find((x) => x.kind === k)!.label;
</script>

<section class="fc" aria-labelledby="cc-gives-h" bind:this={root}>
  <div class="fc-h">
    <h3 id="cc-gives-h">Gives</h3>
    <span class="fact">{rows.length ? `${rows.length} of ${KINDS.length} kinds` : 'Nothing yet'}</span>
  </div>
  <div class="fc-b gives">
    {#each rows as kind (kind)}
      <div class="rw" data-row={kind} role="group" aria-label={labelOf(kind)} transition:slide={fold()}>
        <div class="rw-h">
          <span class="cap">{labelOf(kind)}</span>
          <IconButton label="Remove {labelOf(kind).toLowerCase()}" icon="x" size="s" onclick={() => removeRow(kind)} />
        </div>
        {#if kind === 'days'}
          <div class="ln">
            <input id="cc-days" class="ui-input num" inputmode="numeric" autocomplete="off" bind:value={days} aria-label="Days of subscription" aria-invalid={errors.days ? 'true' : undefined} aria-describedby="cc-days-h" />
            <span class="unit">days</span>
            <Picks values={DAY_PICKS.map((n) => ({ value: String(n), label: daysText(n) }))} current={days.trim()} set={(v) => (days = v)} label="Quick picks" />
          </div>
          {#if errors.days}<p class="ui-error">{errors.days}</p>{/if}
          <p class="h" id="cc-days-h">{checkout ? 'Given when Paddle confirms the checkout.' : skipNow ? 'Given at once, with no checkout and no renewal.' : 'Added after a running subscription. Redeeming opens a 0$ Polar checkout (a free trial).'}</p>
          {#if trial}
            <label class="ui-check"><input class="ui-switch" type="checkbox" role="switch" bind:checked={renew} />Auto-renew after the trial</label>
          {/if}
          {#if canSkip}
            <label class="ui-check"><input type="checkbox" bind:checked={skip} disabled={checkout || !days.trim()} />Skip the payment step</label>
          {/if}
        {:else if kind === 'cosmetics' && catalog}
          <CosmeticsPick badges={[...catalog.badges.values()]} paints={[...catalog.paints.values()]} bind:badgeIds bind:paintIds error={errors.cosmetics} />
        {:else if kind === 'item'}
          <select id="cc-item" class="ui-input" bind:value={itemId} aria-label="Shop item" aria-invalid={errors.item ? 'true' : undefined}>
            <option value="">Pick a shop item</option>
            {#each itemChoices as i (i.id)}<option value={i.id}>{clean(i.name)}</option>{/each}
          </select>
          {#if errors.item}<p class="ui-error">{errors.item}</p>{/if}
        {:else if kind === 'events'}
          <div class="evs" role="group" aria-label="Events">
            {#each eventChoices as ev (ev.id)}
              <label class="ui-check"><input type="checkbox" value={ev.id} checked={eventIds.includes(ev.id)} onchange={(e) => (eventIds = e.currentTarget.checked ? [...eventIds, ev.id] : eventIds.filter((x) => x !== ev.id))} /><bdi>{clean(ev.title)}</bdi></label>
            {/each}
          </div>
          <p class="h">Each gives its set, badges and paints.</p>
          {#if errors.events}<p class="ui-error">{errors.events}</p>{/if}
        {/if}
      </div>
    {/each}
    {#if available.length}
      <div class="add" role="group" aria-label="Add reward">
        {#each available as k (k.kind)}
          <button class="ui-btn secondary small" type="button" onclick={() => addRow(k.kind)}><Icon name="plus" size={14} />{k.label}</button>
        {/each}
      </div>
    {/if}
    {#if errors.gives}<p class="ui-error">{errors.gives}</p>{/if}
    <div class="gate">
      <label class="ui-check"><input type="checkbox" bind:checked={checkout} onchange={(e) => reveal(e, 'cc-price')} />Redeeming goes through a Paddle checkout first</label>
      {#if checkout}
        <div class="sub" transition:slide={fold()}>
          <input id="cc-price" class="ui-input mono price" bind:value={priceId} maxlength="68" autocomplete="off" spellcheck="false" placeholder="pri_01h…" aria-label="Paddle price" aria-invalid={errors.price ? 'true' : undefined} />
          {#if errors.price}<p class="ui-error">{errors.price}</p>{/if}
          <p class="h">The person enters payment details in Paddle’s checkout first; the code gives its rewards once Paddle confirms it. A use is held for an hour while it is open.</p>
        </div>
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
  .mono { font-family: var(--font-mono); }
  .price { max-width: 320px; }
  .ui-check { font-size: var(--t-small); min-height: 32px; }
  .ui-error { margin: 0; }
  .gives { gap: 0; }
  .rw { display: grid; gap: 8px; padding: 0 0 12px; margin-bottom: 12px; border-bottom: 1px solid var(--border); min-width: 0; }
  .rw-h { display: flex; align-items: center; justify-content: space-between; gap: 8px; }
  .add { display: flex; flex-wrap: wrap; gap: 6px; }
  .gives > .ui-error { margin-top: 8px; }
  .gate { display: grid; gap: 6px; margin-top: 12px; padding-top: 8px; border-top: 1px solid var(--border); }
  .evs { display: grid; gap: 2px; }
</style>
