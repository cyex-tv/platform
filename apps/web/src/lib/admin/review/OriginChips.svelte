<script lang="ts">
  // Where an upload came from and what script its name is in (ADR 0046). On a card or row (compact)
  // only the uploader's country at upload time, flag and name; its region is in the tooltip. In the
  // inspector also the region and the name's script when it isn't Latin, as small neutral chips.
  // Nothing for an unknown one. Hints for the reviewer only: never a verdict on their own.
  import { flagSrc, originChips, type Only } from './origin';

  // Any emote: the review queue's rows carry the fields (REVIEW_QUEUE), other reads don't.
  type Origin = { uploadCountry?: string | null; uploadRegion?: string | null; nameScript?: string | null };
  /** `only`: each chip links to the queue showing just its group. */
  type Props = { emote: object; compact?: boolean; only?: Only };
  let { emote, compact = false, only }: Props = $props();

  const o = $derived(originChips(emote as Origin));
  const flag = $derived(o.country ? flagSrc(o.country.code) : null);
  const from = $derived(o.country ? `Uploaded from ${o.country.name}${compact && o.region ? ` (${o.region})` : ''}` : '');
  // A code without a flag of its own: the name alone.
  let missing = $state<string | null>(null);
</script>

{#snippet country()}
  {#if o.country}
    {#if flag && missing !== flag}<img class="flag" src={flag} width="16" height="12" alt="" loading="lazy" decoding="async" onerror={() => (missing = flag)} />{/if}<span class="sr-only">{'Uploaded from '}</span><span class="cn">{o.country.name}</span>
  {/if}
{/snippet}

{#if compact}
  {#if o.country}<span class="origin from" title={from}>{@render country()}</span>{/if}
{:else if o.country || o.region || o.script}
  <span class="origin">
    {#if o.country}<svelte:element this={only ? 'a' : 'span'} class="chip" href={only?.({ country: o.country.code })} title="{from}{only ? '. Show only this country' : ''}">{@render country()}</svelte:element>{/if}
    {#if o.region}<svelte:element this={only ? 'a' : 'span'} class="chip" href={only?.({ region: o.regionKey! })} title="Upload region{only ? '. Show only this region' : ''}"><span class="sr-only">{'Region: '}</span>{o.region}</svelte:element>{/if}
    {#if o.script}<svelte:element this={only ? 'a' : 'span'} class="chip" href={only?.({ script: o.scriptKey! })} title="Name script{only ? '. Show only this script' : ''}"><span class="sr-only">{'Name script: '}</span>{o.script}</svelte:element>{/if}
  </span>
{/if}

<style>
  .origin { display: inline-flex; flex-wrap: wrap; gap: 4px; min-width: 0; }
  .chip { display: inline-flex; align-items: center; gap: 6px; height: 20px; padding: 0 6px; border-radius: var(--radius); background: var(--neutral-chip);
    font-size: 12px; font-weight: 600; color: var(--muted); white-space: nowrap; }
  a.chip { height: 24px; text-decoration: none; }
  a.chip:focus-visible { outline: 2px solid var(--focus-ring); outline-offset: 1px; }
  @media (hover: hover) { a.chip:hover { background: var(--surface-hover); color: var(--text); } }
  .flag { flex: none; display: block; width: 16px; height: 12px; border-radius: 1px; outline: 1px solid var(--border); outline-offset: -1px; }
  /* One line in a card or row: a long name ends in an ellipsis (the tooltip has it whole). */
  .from { flex-wrap: nowrap; align-items: center; gap: 6px; font-size: 12px; line-height: 18px; color: var(--muted); }
  .from .cn { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
</style>
