<script lang="ts">
  // The review queue's inspector: the picked upload in the panel beside the list and grid views
  // (very wide windows) or in the drawer (everything narrower). Its place in the queue with
  // previous and next, the picture at every size with a line of chat from its uploader on a dark
  // and a light ground (review/Preview), name, uploader, flags, origin and facts (review/Facts),
  // uploader history, duplicates, activity, notes and, once resolved, approvals (review/Context).
  // The verdicts sit at its foot (review/VerdictBar): Deny listing, Delete, More, Approve both and Approve.
  // The keys (A, B, R, P, D, N, J, K, U) are the page's; the panel carries data-inspector so they
  // reach it.
  import type { Snippet } from 'svelte';
  import { bottomBar } from '$lib/tool/bottom-bars.svelte';
  import type { EmoteFieldsFragment } from '$lib/gql/graphql';
  import { count } from '$lib/format';
  import IconButton from '$lib/components/IconButton.svelte';
  import Context from './review/Context.svelte';
  import type { Only } from './review/origin';
  import Facts from './review/Facts.svelte';
  import Preview from './review/Preview.svelte';
  import VerdictBar from './review/VerdictBar.svelte';
  import type { Action, Approvals, Mode, Reviewer } from './queue';

  type Props = {
    emote: EmoteFieldsFragment & { approvals?: Approvals | null };
    /** 1-based place in the whole filtered queue, and its size. */
    place: number;
    total: number;
    busy: boolean;
    resolved: boolean;
    hasPrev?: boolean;
    hasNext: boolean;
    onprev?: () => void;
    onnext: () => void;
    /** The queue shown (the personal-use one only decides personal use) and what this reviewer may do. */
    mode?: Mode;
    reviewer: Reviewer;
    onact: (action: Action) => void;
    /** A resolved upload's approvals were changed in the Approvals tab: the API's answer. */
    onapprovals?: (id: string, a: Approvals) => void;
    /** Reads one upload again: a decision on it was refused, because it changed since it was shown. */
    onreload?: (id: string) => void;
    /** Inside the drawer: no window-high column, and a Close in the head. */
    inDrawer?: boolean;
    onclose?: () => void;
    /** The last verdict and its Undo, over the verdict buttons (the drawer covers the page's own). */
    last?: Snippet;
    /** The queue's address for just one uploader, country, region or script. */
    only?: Only;
  };
  let { emote, place, total, busy, resolved, hasPrev = false, hasNext, onprev, onnext, mode = 'main', reviewer, onact, onapprovals, onreload, inDrawer = false, onclose, last, only }: Props = $props();
  const e = $derived(emote);
</script>

<div class="insp" class:drawer={inDrawer} data-inspector>
  <div class="adm-ip-head">
    <span class="adm-label">Upload <span class="adm-num place" aria-live="polite">{count(place)} / {count(total)}</span></span>
    <IconButton label="Previous upload (K)" icon="chevron-left" size="s" disabled={!hasPrev} onclick={() => onprev?.()} />
    <IconButton label="Next upload (J)" icon="chevron-right" size="s" disabled={!hasNext} onclick={onnext} />
    <IconButton label="Open uploader’s account" icon="circle-user" size="s" tip="bottom-end" href={e.owner ? `/admin/users/${encodeURIComponent(e.owner.id)}` : undefined} disabled={!e.owner} />
    <IconButton label="Open emote page" icon="arrow-up-right" size="s" tip="bottom-end" href="/emotes/{encodeURIComponent(e.id)}" />
    {#if onclose}<IconButton label="Close" icon="x" size="s" tip="bottom-end" onclick={onclose} />{/if}
  </div>

  <div class="adm-ip-body">
    <section class="adm-sec top" aria-label="Sizes"><Preview emote={e} /></section>
    <Facts emote={e} big {only} />
    <Context emote={e} {resolved} {onapprovals} {onreload} {only} idp="ri" />
  </div>

  {#if !resolved}
    <footer class="verdicts" aria-label="Verdict" use:bottomBar>
      {@render last?.()}
      <VerdictBar emote={e} {mode} {reviewer} {busy} keys {onact} />
    </footer>
  {/if}
</div>

<style>
  .insp { display: flex; flex-direction: column; min-height: calc(100svh - var(--top-h)); }
  .insp.drawer { min-height: 100%; }
  .insp.drawer .adm-ip-head { top: 0; }
  .insp .adm-ip-body { flex: 1; }
  .place { margin-left: 8px; letter-spacing: 0; text-transform: none; color: var(--muted); }
  .top { padding-top: 16px; }
  .verdicts { display: grid; gap: 10px; position: sticky; bottom: 0; padding: 10px 16px; border-top: 1px solid var(--border); background: var(--surface); }
</style>
