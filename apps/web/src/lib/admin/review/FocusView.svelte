<script lang="ts">
  // Focus: one upload at a time, and only its picture on screen. Its place in the queue with
  // previous and next, the picture at every size on a dark or light chat ground, its facts, the
  // uploader's history and duplicates beside it, and a sticky action bar at the foot. After a verdict the next
  // upload is up at once (the page sends the verdict after its undo time); U undoes the last.
  // The keys are the page's.
  import type { EmoteFieldsFragment } from '$lib/gql/graphql';
  import { count } from '$lib/format';
  import Icon from '$lib/components/Icon.svelte';
  import { ready, src } from '$lib/emote';
  import { bottomBar } from '$lib/tool/bottom-bars.svelte';
  import { sizes } from '../queue';
  import Context from './Context.svelte';
  import type { Only } from './origin';
  import Facts from './Facts.svelte';
  import LastVerdict from './LastVerdict.svelte';
  import Preview from './Preview.svelte';
  import VerdictBar from './VerdictBar.svelte';
  import type { Last } from './verdicts.svelte';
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
    last: Last | null;
    undoNext: Last | null;
    undoable: number;
    onundo: () => void;
    /** The upload after this one: its pictures load ahead, so it is there at once. */
    next?: EmoteFieldsFragment | null;
    /** The queue's address for just one uploader, country, region or script. */
    only?: Only;
  };
  let { emote, place, total, hasPrev, hasNext, onprev, onnext, busy = false, mode = 'main', reviewer, onact, last, undoNext, undoable, onundo, next = null, only }: Props = $props();
  const e = $derived(emote);
  $effect(() => {
    if (next && ready(next)) for (const f of sizes(next.files)) new Image().src = src(next, f.scale as 1 | 2 | 3 | 4);
  });
</script>

<div class="focus" data-inspector data-focus-view>
  <nav class="nav" aria-label="Upload">
    <button class="ui-btn ghost small" type="button" disabled={!hasPrev} onclick={onprev} aria-label="Previous upload" title="Previous (K)" aria-keyshortcuts="K ArrowLeft"><Icon name="chevron-left" size={15} /><span class="w">Previous</span></button>
    <span class="place adm-num" aria-live="polite"><b>{count(place)}</b> / {count(total)}</span>
    <button class="ui-btn ghost small" type="button" disabled={!hasNext} onclick={onnext} aria-label="Next upload" title="Next (J)" aria-keyshortcuts="J ArrowRight"><span class="w">Next</span><Icon name="chevron-right" size={15} /></button>
    <span class="fill"></span>
    <a class="ui-btn ghost small open" href="/emotes/{encodeURIComponent(e.id)}" target="_blank" rel="noopener" aria-label="Open emote page" title="Open emote page"><Icon name="arrow-up-right" size={15} /></a>
  </nav>

  <div class="cols">
    <div class="stage"><Preview emote={e} layout="focus" /></div>
    <div class="side">
      <Facts emote={e} big headingId="focus-name" {only} />
      <Context emote={e} resolved={false} {only} idp="fv" pictures={false} />
    </div>
  </div>

  <div class="bar" role="region" aria-label="Verdict for {e.name}" use:bottomBar>
    <div class="last"><LastVerdict {last} next={undoNext} {undoable} {onundo} /></div>
    <div class="vb"><VerdictBar emote={e} {mode} {reviewer} {busy} keys {onact} /></div>
  </div>
</div>

<style>
  .focus { display: grid; gap: 12px; min-width: 0; container-type: inline-size; }
  .nav { display: flex; align-items: center; gap: 6px; min-width: 0; min-height: 40px; }
  .place { padding: 0 4px; color: var(--muted); white-space: nowrap; }
  .place b { color: var(--text); font-weight: 600; }
  .fill { flex: 1; }
  .open { width: var(--ctl-s, 32px); padding: 0; justify-content: center; }

  .cols { display: grid; grid-template-columns: minmax(0, 1fr); gap: 16px; align-items: start; }
  .stage, .side { min-width: 0; }
  .side :global(.adm-sec:first-child) { padding-top: 0; }
  /* Wide: the pictures stay in view, everything to decide on is beside them. */
  @container (min-width: 900px) {
    .cols { grid-template-columns: minmax(0, 1fr) minmax(320px, 400px); gap: 24px; }
    .stage { position: sticky; top: calc(var(--top-h) + 12px); }
  }
  /* The action bar sticks to the foot of the window while the column scrolls. The last verdict has
     its own room at the left, the buttons theirs at the right: neither ever moves the other. */
  .bar { position: sticky; bottom: 0; z-index: 2; display: grid; grid-template-columns: minmax(0, 1fr) minmax(0, 560px); align-items: end; gap: 10px 24px; margin: 0 calc(-1 * var(--page-pad)); padding: 10px var(--page-pad);
    border-top: 1px solid var(--border); background: var(--bg); }
  @container (max-width: 859.98px) { .bar { grid-template-columns: minmax(0, 1fr); } }
  @container (max-width: 520px) {
    .w { display: none; }
    .nav { justify-content: space-between; }
    .fill { display: none; }
  }
</style>
