<script lang="ts">
  // An emote's two creator flags (ADR 0039): Overlaying (zero-width) and Private (only their own
  // channel). Nobody chooses listed or unlisted: every emote is unlisted until a moderator approves
  // its public listing, so `visibility` here is only PRIVATE or not (PUBLIC means "not private").
  // NSFW is no flag: NSFW emotes aren't allowed on cyex.tv.
  //   <EmoteFlags bind:zeroWidth bind:visibility id="f1" />
  // `privateLocked`: Private is off and can't be ticked, for this reason (a seasonal version is public).
  // `compact`: only the titles, with the words behind an info icon (the upload form).
  import type { EmoteVisibility } from '$lib/api';
  import InfoTip from '$lib/components/InfoTip.svelte';
  import { FLAG_HINT } from './visibility';

  type Props = { zeroWidth: boolean; visibility: EmoteVisibility; id: string; disabled?: boolean; privateLocked?: string | null; compact?: boolean };
  let { zeroWidth = $bindable(), visibility = $bindable(), id, disabled = false, privateLocked = null, compact = false }: Props = $props();
</script>

{#snippet about(label: string, text: string, tip: string)}
  {#if compact}<InfoTip {label} {text} id={tip} />{/if}
{/snippet}

<div class="checks" class:compact role="group" aria-label="Flags">
  <div class="row">
  <label class="check" for="{id}-overlay">
    <input id="{id}-overlay" type="checkbox" data-testid="flag-overlaying" bind:checked={zeroWidth} {disabled} aria-describedby={compact ? `${id}-overlay-tip` : undefined} />
    <span><strong>Overlaying</strong>{#if !compact}<span class="hint">{FLAG_HINT.overlaying}</span>{/if}</span>
  </label>
  {@render about('Overlaying', FLAG_HINT.overlaying, `${id}-overlay-tip`)}
  </div>
  <div class="row">
  <label class="check" for="{id}-private">
    <input
      id="{id}-private"
      type="checkbox"
      data-testid="flag-private"
      checked={visibility === 'PRIVATE'}
      onchange={(e) => (visibility = e.currentTarget.checked ? 'PRIVATE' : 'PUBLIC')}
      disabled={disabled || !!privateLocked}
      aria-describedby={compact ? `${id}-private-tip` : undefined}
    />
    <span><strong>Private</strong>{#if !compact}<span class="hint">{privateLocked ?? FLAG_HINT.private}</span>{/if}</span>
  </label>
  {@render about('Private', privateLocked ?? FLAG_HINT.private, `${id}-private-tip`)}
  </div>
</div>

<style>
  .checks { display: grid; gap: 2px; }
  .check { display: flex; align-items: flex-start; gap: 10px; min-height: 44px; padding: 6px 0; cursor: pointer; }
  .check input { flex: none; width: 18px; height: 18px; margin: 2px 0 0; accent-color: var(--primary); cursor: inherit; }
  .check input:disabled { cursor: default; }
  .check > span { display: grid; gap: 1px; min-width: 0; }
  .check strong { font-size: var(--t-ui, 14px); font-weight: 600; color: var(--text); }
  .hint { font-size: var(--t-small); line-height: 1.45; color: var(--muted); }
  .check:has(input:disabled) strong { color: var(--muted); }
  .compact { gap: 0; }
  .compact .check { align-items: center; min-height: 30px; padding: 0; }
  .compact .check input { width: 16px; height: 16px; margin: 0; }
  .compact .check strong { font-size: var(--t-small); }
  .compact .row { display: flex; align-items: center; gap: 4px; }
  :global(html[data-input='touch']) .compact .check { min-height: 44px; }
</style>
