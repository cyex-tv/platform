<script lang="ts">
  // Focus: one upload at a time, and only its picture on screen. Its place in the queue with
  // previous and next, the picture big at every size on a dark or light chat ground, its details and history beside it (under it
  // where the column is narrow), and a sticky action bar at the foot. After a verdict the next
  // upload is up at once (the page sends the verdict after its undo time); U undoes the last.
  // The keys are the page's; the hint line names them.
  import type { EmoteFieldsFragment } from '$lib/gql/graphql';
  import { count } from '$lib/format';
  import Icon from '$lib/components/Icon.svelte';
  import Context from './Context.svelte';
  import Facts from './Facts.svelte';
  import Preview from './Preview.svelte';
  import VerdictBar from './VerdictBar.svelte';
  import type { Action, Approvals, Mode, Reviewer } from '../queue';

  type Props = {
    emote: EmoteFieldsFragment & { approvals?: Approvals | null };
    place: number;
    total: number;
    hasPrev: boolean;
    hasNext: boolean;
    onprev: () => void;
    onnext: () => void;
    busy?: boolean;
    mode?: Mode;
    reviewer: Reviewer;
    onact: (a: Action) => void;
    /** Verdicts still inside their undo time: Undo takes back the latest. */
    undoable?: number;
    onundo?: () => void;
  };
  let { emote, place, total, hasPrev, hasNext, onprev, onnext, busy = false, mode = 'main', reviewer, onact, undoable = 0, onundo }: Props = $props();
  const e = $derived(emote);
  const hint = $derived(mode === 'personal' ? 'A approve · D deny · J K move · U undo' : 'A approve · B approve both · R reject · J K move · U undo');
</script>

<div class="focus" data-inspector data-focus-view>
  <nav class="nav" aria-label="Upload">
    <button class="ui-btn ghost small" type="button" disabled={!hasPrev} onclick={onprev} aria-label="Previous upload" title="Previous (K)" aria-keyshortcuts="K ArrowLeft"><Icon name="chevron-left" size={15} /><span class="w">Previous</span></button>
    <span class="place adm-num" aria-live="polite"><b>{count(place)}</b> / {count(total)}</span>
    <button class="ui-btn ghost small" type="button" disabled={!hasNext} onclick={onnext} aria-label="Next upload" title="Next (J)" aria-keyshortcuts="J ArrowRight"><span class="w">Next</span><Icon name="chevron-right" size={15} /></button>
    <span class="keys" aria-hidden="true">{hint}</span>
    <a class="ui-btn ghost small open" href="/emotes/{encodeURIComponent(e.id)}" target="_blank" rel="noopener" aria-label="Open emote page" title="Open emote page"><Icon name="arrow-up-right" size={15} /></a>
  </nav>

  <div class="cols">
    <div class="stage"><Preview emote={e} layout="focus" /></div>
    <div class="side">
      <Facts emote={e} big headingId="focus-name" />
      <Context emote={e} resolved={false} idp="fv" pictures={false} />
    </div>
  </div>

  <div class="bar" role="region" aria-label="Verdict for {e.name}">
    {#if onundo}
      <button class="ui-btn ghost small undo" type="button" disabled={!undoable} onclick={onundo} aria-label="Undo last verdict" aria-keyshortcuts="U" title="Undo the last verdict (U)">
        <Icon name="arrow-left" size={15} /><span class="w">Undo</span>{#if undoable > 1}<span class="adm-num n">{count(undoable)}</span>{/if}
      </button>
    {/if}
    <div class="vb"><VerdictBar emote={e} {mode} {reviewer} {busy} keys {onact} /></div>
  </div>
</div>

<style>
  .focus { display: grid; gap: 12px; min-width: 0; container-type: inline-size; }
  .nav { display: flex; align-items: center; gap: 6px; min-width: 0; min-height: 40px; }
  .place { padding: 0 4px; color: var(--muted); white-space: nowrap; }
  .place b { color: var(--text); font-weight: 600; }
  .keys { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; text-align: right; font-size: var(--t-fine); color: var(--dim); }
  .open { width: var(--ctl-s, 32px); padding: 0; justify-content: center; }
  @media (hover: none) and (pointer: coarse) { .keys { visibility: hidden; } }

  .cols { display: grid; grid-template-columns: minmax(0, 1fr); gap: 16px; align-items: start; }
  .stage { min-width: 0; }
  .side { display: grid; min-width: 0; }
  .side :global(.adm-sec:first-child) { padding-top: 0; }
  @container (min-width: 1040px) {
    .cols { grid-template-columns: minmax(0, 1fr) minmax(340px, 400px); gap: 24px; }
    .stage { position: sticky; top: calc(var(--top-h) + 12px); }
  }

  /* The action bar sticks to the foot of the window while the column scrolls. */
  .bar { position: sticky; bottom: 0; z-index: 2; display: flex; align-items: flex-end; gap: 8px; margin: 0 calc(-1 * var(--page-pad)); padding: 10px var(--page-pad);
    border-top: 1px solid var(--border); background: var(--bg); }
  .vb { flex: 1; min-width: 0; }
  .undo { flex: none; }
  .n { margin-left: 2px; color: var(--dim); }
  @container (max-width: 520px) {
    .w { display: none; }
    .keys { display: none; }
    .nav { justify-content: space-between; }
    .undo { width: var(--ctl-s, 32px); padding: 0; justify-content: center; }
  }
</style>
