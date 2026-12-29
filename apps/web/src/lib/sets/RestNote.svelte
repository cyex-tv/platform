<script lang="ts">
  // The quiet line under a big set's search while the rest of its emotes loads, or when that failed.
  // It lies in the space below its parent (`position: relative`, 28px under it), so nothing moves when
  // it comes or goes.
  import { restLine } from './whole';

  type Props = { loaded: number; total: number; doing?: 'load' | 'search' | 'sort'; failed?: boolean; onretry: () => void };
  let { loaded, total, doing = 'load', failed = false, onretry }: Props = $props();
</script>

<p class="rest" role={failed ? 'alert' : undefined}>
  <span>{restLine(loaded, total, doing, failed)}</span>
  {#if failed}<button type="button" onclick={onretry}>Try again</button>{/if}
</p>

<style>
  .rest { position: absolute; left: 0; right: 0; top: 100%; display: flex; gap: 8px; height: 28px; margin: 0; align-items: center;
    font-size: 12px; line-height: 16px; color: var(--muted); font-variant-numeric: tabular-nums; white-space: nowrap; }
  span { min-width: 0; overflow: hidden; text-overflow: ellipsis; }
  button { position: relative; flex: none; padding: 0; border: 0; background: none; color: var(--text); font: inherit; font-weight: 600;
    text-decoration: underline; text-underline-offset: 3px; cursor: pointer; }
  /* The line is 28px high: the button reaches past it for a finger. */
  button::after { content: ''; position: absolute; inset: -12px -10px; }
</style>
