<script lang="ts">
  // The last verdict and its Undo, always in the same place in the queue's bottom bars: the button
  // at the left (off when there is nothing to take back), what was decided beside it. While the
  // verdict can still be taken back the button's fill runs down. It keeps its room when it
  // is empty, so nothing moves, and it never lies over a button the way a toast did.
  import Icon from '$lib/components/Icon.svelte';
  import { count } from '$lib/format';
  import { UNDO_MS, type Last } from './verdicts.svelte';

  type Props = { last: Last | null; /** The verdict Undo takes back. */ next: Last | null; undoable: number; onundo: () => void };
  let { last, next, undoable, onundo }: Props = $props();
</script>

<div class="lv">
  <button class="ui-btn secondary undo" type="button" disabled={!undoable} onclick={onundo} aria-label="Undo last verdict" aria-keyshortcuts="U" title="Undo the last verdict (U)">
    {#if next}{#key next.id}<span class="time" style:animation-duration="{UNDO_MS}ms" style:animation-delay="{Math.round(next.at - performance.now())}ms" aria-hidden="true"></span>{/key}{/if}
    <Icon name="undo" size={15} /><span>Undo</span>{#if undoable > 1}<span class="more adm-num">{count(undoable)}</span>{/if}<kbd>U</kbd>
  </button>
  <p class="what" role="status">
    {#if last}<span class="ic {last.tone}"><Icon name={last.tone === 'ok' ? 'check' : last.tone === 'no' ? 'x' : 'undo'} size={14} /></span><span class="t" title={last.text}>{last.text}</span>{/if}
  </p>
</div>

<style>
  .lv { display: flex; align-items: center; gap: 10px; min-width: 0; }
  .undo { position: relative; flex: none; overflow: hidden; }
  .undo > :global(*:not(.time)) { position: relative; }
  .time { position: absolute; inset: 0; background: var(--border-strong); transform-origin: 0 50%; animation: run-down linear forwards; }
  @keyframes run-down { to { transform: scaleX(0); } }
  .what { flex: 1; display: flex; align-items: center; gap: 6px; min-width: 0; margin: 0; font-size: var(--t-fine); color: var(--muted); }
  .t { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .ic { display: grid; flex: none; color: var(--dim); }
  .ic.ok { color: var(--green); }
  .ic.no { color: var(--red); }
  .more { flex: none; color: var(--dim); }
  kbd { padding: 0 4px; min-width: 16px; border: 1px solid var(--border-strong); border-radius: var(--radius-sm); font-family: var(--font-mono); font-size: 11px; line-height: 16px; text-align: center; opacity: .75; }
  :global(html[data-input='touch']) kbd { display: none; }
</style>
