<script lang="ts">
  // The emote page's Activity tab (owner request 2026/11/30): only what happened to the emote
  // itself, newest first (`emoteLifecycle`): uploaded, approved or denied (listing and personal
  // use), made public, unlisted or private, renamed, retagged, transferred, deleted, taken down.
  // Set additions are the Channels tab's. Each line: an icon, a plain sentence, who did it when the
  // API names them (the owner, or anyone to staff), and the date and time. Pages are kept once
  // loaded; the pager sits in the tab bar, so this hands its state up (`pager`). No filters
  // (owner rule, 2026/11/22).
  import { untrack } from 'svelte';
  import { SvelteMap } from 'svelte/reactivity';
  import { gql } from '$lib/api';
  import Icon from '$lib/components/Icon.svelte';
  import Problem from '$lib/components/Problem.svelte';
  import State from '$lib/components/State.svelte';
  import PaintedName from '$lib/cosmetics/PaintedName.svelte';
  import { looks, NO_LOOK, wantLooks } from '$lib/cosmetics/store.svelte';
  import ActivityWhen from '$lib/profile/ActivityWhen.svelte';
  import { EMOTE_LIFECYCLE } from '$lib/queries';
  import { rangeLabel } from './emote-page';
  import { iconOf, isRemoval, sentence, type LifecycleLine } from './lifecycle';
  import { CursorTrail, type PagerState } from './pager';

  // `name` and `owner` are still taken (the emote page passes them) but the lines don't need them.
  let { emoteId, pager = $bindable(null) }: { emoteId: string; name?: string; owner?: { id: string; displayName: string; avatar?: string | null } | null; pager?: PagerState | null } = $props();

  const PAGE = 30;
  const pages = new SvelteMap<number, LifecycleLine[]>();
  let trail = new CursorTrail();
  // Answers for an older emote are dropped.
  let round = 0;
  let at = $state(0);
  /** Bumped when the trail learns a page, so `next` is read again. */
  let known = $state(0);
  let busy = $state(false);
  let failed = $state<number | null>(null);

  const rows = $derived(pages.get(at) ?? []);
  const offset = $derived([...pages.entries()].filter(([i]) => i < at).reduce((n, [, r]) => n + r.length, 0));
  $effect(() => wantLooks(rows.map((r) => r.actor?.id)));

  async function go(to: number) {
    if (busy || to < 0) return;
    failed = null;
    if (!pages.has(to)) {
      const start = trail.start(to);
      if (start === undefined) return;
      busy = true;
      const mine = round;
      try {
        const got = (await gql(EMOTE_LIFECYCLE, { emoteId, before: start, limit: PAGE })).emoteLifecycle;
        if (mine !== round) return;
        pages.set(to, got.entries);
        trail.after(to, got.next ?? null);
        known++;
      } catch {
        if (mine === round) failed = to;
        return;
      } finally {
        if (mine === round) busy = false;
      }
      if (mine !== round) return;
    }
    at = to;
  }
  // A new emote starts the feed over.
  $effect(() => {
    void emoteId;
    untrack(() => {
      round++;
      pages.clear();
      trail = new CursorTrail();
      at = 0;
      busy = false;
      failed = null;
      known++;
      void go(0);
    });
  });

  $effect(() => {
    void known;
    pager = {
      range: rows.length && (at > 0 || trail.hasNext(at)) ? rangeLabel(offset, rows.length) : '',
      prev: at > 0,
      next: trail.hasNext(at),
      busy,
      onprev: () => go(at - 1),
      onnext: () => go(at + 1),
    };
  });
</script>

{#if failed !== null && !rows.length}
  <Problem cause="server" onretry={() => failed !== null && go(failed)} home={{ href: '/search', label: 'Browse emotes' }} />
{:else if !pages.has(at)}
  <State kind="loading" title="Loading activity…" />
{:else if !rows.length}
  <State title="No activity yet.">Reviews, renames and other changes to this emote appear here.</State>
{:else}
  <ol class="feed" class:busy data-testid="emote-activity">
    {#each rows as l (l.id)}
      <li class="item" class:bad={isRemoval(l.kind)} data-kind={l.kind}>
        <span class="ic" aria-hidden="true"><Icon name={iconOf(l.kind)} size={16} /></span>
        <span class="line">
          {sentence(l)}{#if l.actor}{' by '}<a href="/users/{encodeURIComponent(l.actor.id)}"><PaintedName name={l.actor.displayName} paint={(looks[l.actor.id] ?? NO_LOOK).paint} font={(looks[l.actor.id] ?? NO_LOOK).fontId} badge={(looks[l.actor.id] ?? NO_LOOK).badge} color={looks[l.actor.id]?.nameColor} badgeSize={16} /></a>{/if}
        </span>
        <span class="when"><ActivityWhen at={l.at} /></span>
      </li>
    {/each}
  </ol>
  {#if failed !== null}<p class="fine err" role="alert">Couldn’t load this page. <button class="link" type="button" onclick={() => failed !== null && go(failed)}>Try again</button></p>{/if}
{/if}

<style>
  p { margin: 0; }
  .feed { list-style: none; margin: 0; padding: 0; transition: opacity var(--fast); }
  .busy { opacity: .6; }
  .item { display: grid; grid-template-columns: 28px minmax(0, 1fr) auto; align-items: center; column-gap: 12px; min-height: 52px; padding: 10px 4px;
    border-top: 1px solid var(--border); }
  .item:first-child { border-top: 0; }
  .ic { display: grid; place-items: center; width: 28px; height: 28px; border: 1px solid var(--border); border-radius: var(--radius-btn); color: var(--muted); }
  .item[data-kind='UPLOADED'] .ic, .item[data-kind='APPROVED'] .ic, .item[data-kind='PERSONAL_APPROVED'] .ic { color: var(--accent-text); }
  .bad .ic { color: var(--red); }
  .line { font-size: var(--t-ui); line-height: 1.45; overflow-wrap: anywhere; color: var(--text); }
  .line a { color: var(--text); font-weight: 500; text-decoration: underline; text-decoration-color: var(--border-strong); text-underline-offset: 3px; }
  .when { font-size: var(--t-small); color: var(--muted); }
  .err { padding-top: 12px; color: var(--muted); }
  .err .link { padding: 0; border: 0; background: none; font: inherit; color: var(--text); text-decoration: underline; cursor: pointer; }
  @media (hover: hover) { .line a:hover { text-decoration-color: currentColor; } }
  /* Phones: the date and time go under the sentence. */
  @media (max-width: 639.98px) {
    .item { grid-template-columns: 28px minmax(0, 1fr); align-items: start; row-gap: 2px; }
    .ic { grid-row: span 2; }
    .when { font-size: var(--t-fine); }
  }
</style>
