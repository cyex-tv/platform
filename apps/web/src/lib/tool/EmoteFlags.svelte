<script lang="ts">
  // An emote's two creator flags (ADR 0039): Overlaying (zero-width) and Private (only their own
  // channel). Nobody chooses listed or unlisted: every emote is unlisted until a moderator approves
  // its public listing, so `visibility` here is only PRIVATE or not (PUBLIC means "not private").
  // NSFW is no flag: NSFW emotes aren't allowed on cyex.tv.
  //   <EmoteFlags bind:zeroWidth bind:visibility id="f1" />
  // `privateLocked`: Private is off and can't be ticked, for this reason (a seasonal version is public).
  // `compact`: one short line per flag (the upload form); the full words stay for screen readers and as a tooltip.
  import type { EmoteVisibility } from '$lib/api';
  import { FLAG_HINT, FLAG_HINT_SHORT } from './visibility';

  type Props = { zeroWidth: boolean; visibility: EmoteVisibility; id: string; disabled?: boolean; privateLocked?: string | null; compact?: boolean };
  let { zeroWidth = $bindable(), visibility = $bindable(), id, disabled = false, privateLocked = null, compact = false }: Props = $props();
</script>

<div class="checks" class:compact role="group" aria-label="Flags">
  <label class="check" for="{id}-overlay" title={compact ? FLAG_HINT.overlaying : undefined}>
    <input id="{id}-overlay" type="checkbox" data-testid="flag-overlaying" bind:checked={zeroWidth} {disabled} />
    <span><strong>Overlaying</strong><span class="hint">{compact ? FLAG_HINT_SHORT.overlaying : FLAG_HINT.overlaying}</span></span>
  </label>
  <label class="check" for="{id}-private" title={compact && !privateLocked ? FLAG_HINT.private : undefined}>
    <input
      id="{id}-private"
      type="checkbox"
      data-testid="flag-private"
      checked={visibility === 'PRIVATE'}
      onchange={(e) => (visibility = e.currentTarget.checked ? 'PRIVATE' : 'PUBLIC')}
      disabled={disabled || !!privateLocked}
    />
    <span><strong>Private</strong><span class="hint">{privateLocked ?? (compact ? FLAG_HINT_SHORT.private : FLAG_HINT.private)}</span></span>
  </label>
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
  .compact .check > span { display: flex; align-items: baseline; gap: 8px; }
  .compact .check strong { flex: none; font-size: var(--t-small); }
  .compact .hint { font-size: var(--t-fine); }
  :global(html[data-input='touch']) .compact .check { min-height: 44px; }
</style>
