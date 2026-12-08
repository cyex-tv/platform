<script lang="ts">
  // Resolved: one row per decided upload, saying what was decided and by whom. The picture and
  // name with the uploader; the decision (public listing and personal use approved or denied, or
  // rejected outright) as words in their state colour; who decided and when; the reason given. A
  // row opens the upload in the inspector, where its approvals can be changed (Approvals tab).
  // "Back to queue" (requeueEmotes) shows only where the API takes it: an upload still pending.
  // Who, when and why come from each upload's history, loaded as its row comes into view (four
  // at a time); see resolved.ts for the API slot that would make this one load.
  import { gql } from '$lib/api';
  import { clean, date, dateTime } from '$lib/format';
  import type { EmoteFieldsFragment } from '$lib/gql/graphql';
  import { EMOTE_HISTORY } from '$lib/queries';
  import PaintedName from '$lib/cosmetics/PaintedName.svelte';
  import Icon from '$lib/components/Icon.svelte';
  import Thumb from '$lib/tool/Thumb.svelte';
  import { lookUp, who } from '../names.svelte';
  import type { Approvals, HistoryEntry } from '../queue';
  import OriginChips from './OriginChips.svelte';
  import { canRequeue, decisionOf } from './resolved';

  type Row = EmoteFieldsFragment & { approvals?: Approvals | null };
  type Props = {
    items: Row[];
    cur: string | null;
    inspected: string | null;
    loading?: boolean;
    el?: HTMLUListElement;
    onfocus: (id: string) => void;
    onopen: (id: string) => void;
    onrequeue?: (e: Row) => void;
  };
  let { items, cur, inspected, loading = false, el = $bindable(), onfocus, onopen, onrequeue }: Props = $props();

  // Histories by emote id: undefined until asked, null while loading or after a failure.
  const histories = $state<Record<string, readonly HistoryEntry[] | null>>({});
  const failed = $state<Record<string, boolean>>({});
  const asked = new Set<string>();
  const queue: string[] = [];
  let running = 0;
  const PARALLEL = 4;
  function pump() {
    while (running < PARALLEL && queue.length) {
      const id = queue.shift()!;
      running++;
      gql(EMOTE_HISTORY, { emoteId: id })
        .then((r) => {
          histories[id] = r.emoteHistory;
          const by = r.emoteHistory.map((h) => h.actorId).filter((x): x is string => !!x);
          lookUp(by);
        })
        .catch(() => {
          // Who and when stay unknown for this row; the decision itself still shows.
          delete histories[id];
          failed[id] = true;
          asked.delete(id);
        })
        .finally(() => {
          running--;
          pump();
        });
    }
  }
  function want(id: string) {
    if (asked.has(id)) return;
    asked.add(id);
    histories[id] = null;
    queue.push(id);
    pump();
  }
  /** Loads a row's history once it is near the view. */
  function seen(node: HTMLElement, id: string) {
    if (typeof IntersectionObserver === 'undefined') {
      want(id);
      return;
    }
    const io = new IntersectionObserver((es) => {
      if (es.some((x) => x.isIntersecting)) {
        want(id);
        io.disconnect();
      }
    }, { rootMargin: '200px 0px' });
    io.observe(node);
    return { destroy: () => io.disconnect() };
  }
</script>

<div class="rl">
  <div class="head" aria-hidden="true"><span></span><span>Upload</span><span class="c-dec">Decision</span><span class="c-by">Decided</span><span class="c-why">Reason</span><span></span></div>
  <ul class="rows" bind:this={el} aria-label="Resolved uploads" aria-busy={loading}>
    {#each items as e (e.id)}
      {@const d = decisionOf(e, histories[e.id])}
      {@const byName = d.by ? who(d.by)?.name : null}
      <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_click_events_have_key_events, a11y_no_noninteractive_element_interactions -->
      <li class="row" class:cur={e.id === cur} data-card={e.id} tabindex={e.id === cur ? 0 : -1} use:seen={e.id}
        aria-current={inspected === e.id ? 'true' : undefined} aria-label="{clean(e.name)}: {d.refused ?? d.parts.map((p) => `${p.label} ${p.value}`).join(', ')}"
        onfocus={() => onfocus(e.id)} onclick={(ev) => { if (!(ev.target as HTMLElement).closest('a, button')) onopen(e.id); }}>
        <span class="pic"><Thumb emote={e} name="" box={36} /></span>
        <span class="main">
          <span class="nm" title={clean(e.name)}><bdi>{clean(e.name)}</bdi></span>
          <span class="sub">{#if e.owner}<PaintedName accountId={e.owner.id} name={e.owner.displayName} />{:else}Unknown{/if}<OriginChips emote={e} compact /></span>
        </span>
        <span class="c-dec dec">
          {#if d.refused}
            <span class="v bad"><Icon name="x" size={13} />{d.refused}</span>
          {:else}
            {#each d.parts as p (p.label)}
              <span class="v {p.tone}"><span class="k">{p.label}</span>{p.value}</span>
            {/each}
          {/if}
        </span>
        <span class="c-by by">
          {#if failed[e.id] && !asked.has(e.id)}
            <span class="wait">Couldn’t load</span>
          {:else if !histories[e.id]}
            <span class="wait" aria-label="Loading">…</span>
          {:else}
            {#if d.by}<a href="/admin/users/{encodeURIComponent(d.by)}"><PaintedName accountId={d.by} name={byName ?? d.by.slice(-8)} /></a>{:else}<span class="sys">System</span>{/if}
            {#if d.at}<time class="adm-num" datetime={d.at} title={dateTime(d.at)}>{date(d.at)}</time>{/if}
          {/if}
        </span>
        <span class="c-why why" title={d.reason ?? undefined}>{#if d.reason}<bdi>{d.reason}</bdi>{:else}<span class="none">No reason</span>{/if}</span>
        <span class="act">
          {#if onrequeue && canRequeue(e)}
            <button class="ui-btn ghost small" type="button" onclick={() => onrequeue(e)} aria-label="Back to queue: {clean(e.name)}" title="Back to the end of the queue"><Icon name="refresh" size={14} /><span>Back to queue</span></button>
          {/if}
          <button class="ui-btn ghost small" type="button" onclick={() => onopen(e.id)} aria-label="Change decision for {clean(e.name)}"><Icon name="pencil" size={14} /><span>Change</span></button>
        </span>
      </li>
    {/each}
  </ul>
</div>

<style>
  .rl { container-type: inline-size; min-width: 0; }
  .head, .row { display: grid; grid-template-columns: 40px minmax(140px, 1.2fr) minmax(170px, 1fr) minmax(130px, .8fr) minmax(0, 1.2fr) auto; align-items: center; column-gap: 12px; }
  .head { min-height: 30px; padding: 0 8px; border-bottom: 1px solid var(--border); font-size: var(--t-label); font-weight: 600; letter-spacing: .06em; text-transform: uppercase; color: var(--dim); }
  .rows { list-style: none; margin: 0; padding: 0; }
  .row { min-height: 56px; padding: 6px 8px; border-bottom: 1px solid var(--border); cursor: pointer; content-visibility: auto; contain-intrinsic-size: auto 56px;
    transition: background-color var(--fast); }
  .row:focus-visible { outline: 2px solid var(--focus-ring); outline-offset: -2px; }
  .row.cur:not([aria-current]) { box-shadow: inset 2px 0 0 var(--border-strong); }
  .row[aria-current] { box-shadow: inset 3px 0 0 var(--accent); background: var(--row-hover); }
  @media (hover: hover) { .row:hover { background: var(--row-hover); } }
  .pic { display: grid; place-items: center; width: 40px; height: 40px; }
  .main { display: grid; min-width: 0; }
  .nm { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-size: var(--t-small); font-weight: 600; }
  .sub { display: flex; align-items: center; gap: 6px; min-width: 0; font-size: var(--t-fine); }
  .dec { display: flex; flex-wrap: wrap; gap: 2px 12px; min-width: 0; font-size: var(--t-fine); font-weight: 600; }
  .v { display: inline-flex; align-items: center; gap: 4px; white-space: nowrap; }
  .k { font-weight: 400; color: var(--dim); }
  .ok { color: var(--green); }
  .bad { color: var(--red); }
  .wait { color: var(--dim); }
  .by { display: grid; min-width: 0; font-size: var(--t-fine); }
  .by a { min-width: 0; overflow: hidden; text-decoration: none; }
  @media (hover: hover) { .by a:hover { text-decoration: underline; text-underline-offset: 2px; } }
  .by time { font-size: 12px; color: var(--dim); }
  .sys { color: var(--muted); }
  .why { min-width: 0; overflow: hidden; display: -webkit-box; -webkit-line-clamp: 2; line-clamp: 2; -webkit-box-orient: vertical; font-size: var(--t-fine); color: var(--muted); overflow-wrap: anywhere; }
  .none { color: var(--dim); }
  .act { display: flex; gap: 4px; justify-self: end; }
  @container (max-width: 980px) {
    .head { display: none; }
    .row { grid-template-columns: 40px minmax(0, 1fr) auto; grid-template-areas: 'pic main act' 'pic dec act' 'pic by act' 'pic why act'; row-gap: 2px; align-items: start; padding: 8px; }
    .pic { grid-area: pic; }
    .main { grid-area: main; }
    .dec { grid-area: dec; }
    .by { grid-area: by; display: flex; gap: 8px; align-items: baseline; }
    .why { grid-area: why; }
    .act { grid-area: act; align-self: center; flex-direction: column; }
  }
  @container (max-width: 520px) {
    .act :global(.ui-btn span) { display: none; }
    .act :global(.ui-btn) { width: var(--ctl-s, 32px); padding: 0; justify-content: center; }
  }
</style>
