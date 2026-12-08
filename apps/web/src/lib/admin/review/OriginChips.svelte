<script lang="ts">
  // Where an upload came from and what script its name is in (ADR 0046), as small neutral chips:
  // the uploader's country at upload time (its two-letter code in mono, the name in the tooltip),
  // its region, and the name's script when it isn't Latin. Nothing for an unknown country or
  // region, or a Latin name. Hints for the reviewer only: never a verdict on their own.
  import { originChips } from './origin';

  // Any emote: the review queue's rows carry the fields (REVIEW_QUEUE), other reads don't.
  type Origin = { uploadCountry?: string | null; uploadRegion?: string | null; nameScript?: string | null };
  type Props = { emote: object; compact?: boolean };
  let { emote, compact = false }: Props = $props();

  const o = $derived(originChips(emote as Origin));
</script>

{#if o.country || o.region || o.script}
  <span class="origin" class:compact>
    {#if o.country}<span class="chip cc" title="Uploaded from {o.country.name}"><span class="sr-only">Uploaded from {o.country.name}</span><span aria-hidden="true">{o.country.code}</span></span>{/if}
    {#if o.region}<span class="chip" title="Upload region"><span class="sr-only">{'Region: '}</span>{o.region}</span>{/if}
    {#if o.script}<span class="chip" title="Name script"><span class="sr-only">{'Name script: '}</span>{o.script}</span>{/if}
  </span>
{/if}

<style>
  .origin { display: inline-flex; flex-wrap: wrap; gap: 4px; min-width: 0; }
  .chip { display: inline-flex; align-items: center; height: 20px; padding: 0 6px; border-radius: var(--radius); background: var(--neutral-chip);
    font-size: 12px; font-weight: 600; color: var(--muted); white-space: nowrap; }
  .cc { font-family: var(--font-mono); font-weight: 500; letter-spacing: .02em; }
  /* One line in a queue card: the country code stays, longer chips end in an ellipsis (each keeps its title) instead of wrapping. */
  .compact { flex-wrap: nowrap; overflow: hidden; }
  .compact .chip { display: block; flex: 0 1 auto; min-width: 0; height: 18px; line-height: 18px; font-size: 11px; overflow: hidden; text-overflow: ellipsis; }
  .compact .cc { flex-shrink: 0; }
</style>
