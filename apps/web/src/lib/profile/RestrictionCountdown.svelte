<script lang="ts">
  // The time left, ticking. Not a live region: a screen reader isn't told every second, it reads
  // the words when it gets there. Its line is there before the first tick, so nothing moves.
  import { countdownText, watchCountdown } from './restriction';

  let { at, onend }: { at: number; onend?: () => void } = $props();
  let left = $state<number | null>(null);
  $effect(() => watchCountdown(at, (ms) => (left = ms), () => onend?.()));
</script>

<span class="left">{left === null ? '\u00a0' : countdownText(left)}</span>

<style>
  .left { display: block; font-variant-numeric: tabular-nums; }
</style>
