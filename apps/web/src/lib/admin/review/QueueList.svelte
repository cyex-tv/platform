<script lang="ts">
  // List: dense rows, one upload each: tick, picture, name with its frames and flags, uploader in their
  // paint, where it came from (a slot until the API has it), when, and inline Reject,
  // Approve both and Approve. The focused row is the list's one tab stop; the page
  // moves it with ↑ ↓ (or J K) and opens it with Enter. Narrow lists fold the uploader and the
  // date under the name.
  import { ready } from '$lib/emote';
  import { clean, date, dateTime } from '$lib/format';
  import PaintedName from '$lib/cosmetics/PaintedName.svelte';
  import Thumb from '$lib/tool/Thumb.svelte';
  import PickBox from '../PickBox.svelte';
  import { approvalChips, type Action, type Mode, type Reviewer } from '../queue';
  import { verdictsFor } from './actions';
  import { cardClick, noTextRange, type Pick } from './pick';
  import { originChips } from './origin';
  import OriginChips from './OriginChips.svelte';
  import { framesText, type Card } from './queue-state';
  import QuickActions from './QuickActions.svelte';

  type Props = {
    items: Card[];
    cur: string | null;
    inspected: string | null;
    picked: Set<string>;
    subscribers: Set<string>;
    busy: string | null;
    mode: Mode;
    reviewer: Reviewer;
    loading?: boolean;
    el?: HTMLUListElement;
    onfocus: (id: string) => void;
    onopen: (id: string) => void;
    onpick: (id: string, how: Pick) => void;
    onact: (e: Card, a: Action) => void;
  };
  let { items, cur, inspected, picked, subscribers, busy, mode, reviewer, loading = false, el = $bindable(), onfocus, onopen, onpick, onact }: Props = $props();
  const verdicts = $derived(verdictsFor(mode, reviewer));
  // The Country column shows only when a row has one.
  const hasOrigin = $derived(items.some((e) => !!originChips(e as Parameters<typeof originChips>[0]).country));
</script>

<div class="ql" class:no-origin={!hasOrigin} class:three={!!verdicts.quiet}>
  <div class="head" aria-hidden="true">
    <span></span><span></span><span>Upload</span><span class="c-up">Uploader</span><span class="c-or">Country</span><span class="c-at">Uploaded</span><span class="c-act">Verdict</span>
  </div>
  <ul class="rows" bind:this={el} aria-label="Uploads" aria-describedby="queue-keys" aria-busy={loading}>
    {#each items as e (e.id)}
      {@const frames = framesText(e)}
      <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_click_events_have_key_events, a11y_no_noninteractive_element_interactions -->
      <li class="row" class:cur={e.id === cur} class:gone={busy === e.id} class:picked={picked.has(e.id)} data-card={e.id} tabindex={e.id === cur ? 0 : -1}
        aria-current={inspected === e.id ? 'true' : undefined}
        aria-label="{clean(e.name)}, by {clean(e.owner?.displayName) || 'unknown'}{picked.has(e.id) ? ', selected' : ''}"
        onfocus={() => onfocus(e.id)} onmousedown={noTextRange} onclick={(ev) => cardClick(ev, e.id, onopen, onpick)}>
        <PickBox checked={picked.has(e.id)} label="Select {clean(e.name)}" onpick={(ev) => onpick(e.id, ev.shiftKey ? 'range' : 'toggle')} />
        <span class="pic">{#if ready(e)}<Thumb emote={e} name="" box={36} />{:else}<span class="ui-spinner" aria-hidden="true"></span>{/if}</span>
        <span class="main">
          <span class="nm" title={clean(e.name)}><bdi>{clean(e.name)}</bdi></span>
          <span class="adm-flags fl">
            {#if frames}<span>{frames}</span>{/if}
            {#if e.owner && subscribers.has(e.owner.id)}<span class="on">Subscriber</span>{/if}
            {#if !ready(e)}<span>No files</span>{/if}
            {#if e.flags.private}<span class="on">Private</span>{/if}
            {#each approvalChips(e, false) as c (c.text)}<span class={c.tone}>{c.text}</span>{/each}
            {#if e.flags.zeroWidth}<span>Zero-width</span>{/if}
            {#if e.flags.wide}<span>Wide</span>{/if}
            <span class="fold">{#if e.owner}<PaintedName accountId={e.owner.id} name={e.owner.displayName} />{/if} · {date(e.createdAt)}</span>
          </span>
        </span>
        <span class="c-up up">{#if e.owner}<PaintedName accountId={e.owner.id} name={e.owner.displayName} />{:else}Unknown{/if}</span>
        <span class="c-or"><OriginChips emote={e} compact /></span>
        <time class="c-at adm-num at" datetime={e.createdAt} title={dateTime(e.createdAt)}>{date(e.createdAt)}</time>
        <span class="c-act act"><QuickActions emote={e} {mode} {reviewer} busy={busy === e.id} onact={(a) => onact(e, a)} /></span>
      </li>
    {/each}
  </ul>
</div>

<style>
  .ql { container-type: inline-size; min-width: 0; }
  /* The verdicts' width is set, so the head's words stand over their columns. */
  .ql { --act: 200px; }
  .ql.three { --act: 324px; }
  .head, .row { display: grid; grid-template-columns: 32px 40px minmax(0, 1fr) minmax(110px, 180px) minmax(0, 170px) 88px var(--act); align-items: center; column-gap: 10px; }
  .head { min-height: 30px; padding: 0 8px; border-bottom: 1px solid var(--border); font-size: var(--t-label); font-weight: 600; letter-spacing: .06em; text-transform: uppercase; color: var(--dim); }
  .head .c-act { text-align: right; }
  .c-or { display: flex; min-width: 0; overflow: hidden; }
  .row { scroll-margin-bottom: 72px; } /* clear of the bar at the foot */
  .rows { list-style: none; margin: 0; padding: 0; }
  .row { min-height: 52px; padding: 4px 8px; border-bottom: 1px solid var(--border); cursor: pointer; content-visibility: auto; contain-intrinsic-size: auto 52px;
    transition: background-color var(--fast); }
  .row:focus-visible { outline: 2px solid var(--focus-ring); outline-offset: -2px; }
  .row.cur:not([aria-current]) { box-shadow: inset 0 0 0 1px var(--border-strong); }
  /* Picked is the fill; the one in the inspector has an even ring on a neutral ground. */
  .row[aria-current] { background: var(--surface-hover); box-shadow: inset 0 0 0 1px var(--accent-border); }
  .row.picked { background: var(--accent-dim); }
  .row.gone { opacity: .5; }
  @media (hover: hover) { .row:not([aria-current], .picked):hover { background: var(--row-hover); } }
  .pic { display: grid; place-items: center; width: 40px; height: 40px; }
  .main { display: grid; min-width: 0; }
  .nm { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-size: var(--t-small); font-weight: 600; }
  .picked .nm { font-weight: 700; }
  .fl { flex-wrap: nowrap; overflow: hidden; font-size: 12px; min-height: 16px; }
  .fold { display: none; color: var(--dim); white-space: nowrap; }
  .up { display: flex; min-width: 0; font-size: var(--t-fine); }
  .at { font-size: 12px; color: var(--dim); white-space: nowrap; }
  .act { justify-self: end; }
  .no-origin .head, .no-origin .row { grid-template-columns: 32px 40px minmax(0, 1fr) minmax(110px, 200px) 88px var(--act); }
  .no-origin .c-or { display: none; }

  @container (max-width: 1040px) {
    .head, .row { grid-template-columns: 32px 40px minmax(0, 1fr) minmax(0, 110px) var(--act); }
    .no-origin .head, .no-origin .row { grid-template-columns: 32px 40px minmax(0, 1fr) var(--act); }
    .c-up, .c-at { display: none; }
    .fold { display: inline-flex; gap: 4px; min-width: 0; }
  }
  @container (max-width: 640px) {
    .head { display: none; }
    .head, .row, .no-origin .row { grid-template-columns: 32px 36px minmax(0, 1fr) auto; column-gap: 8px; }
    .c-or { display: none; }
    /* Phones keep Approve and Reject inline; Approve both is in the inspector. */
    .act :global(.quiet) { display: none; }
    .act :global(.ui-btn span) { display: none; }
    .act :global(.ui-btn) { width: var(--ctl-s, 32px); padding: 0; justify-content: center; }
  }
</style>
