<script lang="ts">
  // SLOT (API in progress): where an upload came from and what script its name is in, as small
  // neutral chips: the uploader's country and region at upload time (`uploadCountry`,
  // `uploadRegion`) and the name's script (`nameScript`, e.g. Latin, Cyrillic). The queue's emote
  // type doesn't carry them yet; this reads them if present and shows nothing otherwise, so the
  // fields light up here (cards, rows, focus, inspector) once the API and EmoteFields have them.
  type Origin = { uploadCountry?: string | null; uploadRegion?: string | null; nameScript?: string | null };
  type Props = { emote: object; compact?: boolean };
  let { emote, compact = false }: Props = $props();

  const o = $derived(emote as Origin);
  const place = $derived([o.uploadCountry, o.uploadRegion].filter((x): x is string => !!x && !!x.trim()).join(' · '));
</script>

{#if place || o.nameScript}
  <span class="origin" class:compact>
    {#if place}<span class="chip" title="Uploaded from"><span class="sr-only">Uploaded from </span>{place}</span>{/if}
    {#if o.nameScript}<span class="chip" title="Name script"><span class="sr-only">Name script: </span>{o.nameScript}</span>{/if}
  </span>
{/if}

<style>
  .origin { display: inline-flex; flex-wrap: wrap; gap: 4px; min-width: 0; }
  .chip { display: inline-flex; align-items: center; height: 20px; padding: 0 6px; border-radius: var(--radius); background: var(--neutral-chip);
    font-size: 12px; font-weight: 600; color: var(--muted); white-space: nowrap; }
  .compact .chip { height: 18px; font-size: 11px; }
</style>
