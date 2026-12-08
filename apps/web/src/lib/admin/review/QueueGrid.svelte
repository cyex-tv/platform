<script lang="ts">
  // Grid: a contact sheet of cards (picture, name, uploader in their paint, flags, origin, date)
  // sharing hairlines. Each card has its quick verdicts (Approve, the quieter Approve both,
  // Reject) at its top right, shown on hover or focus (always on touch), and a tick at its top
  // left for bulk actions. The focused card is the sheet's one tab stop; the page moves it with
  // the arrow keys and opens it with Enter.
  import { avifFailed, pictureFor, ready, size } from '$lib/emote';
  import { avifSupported } from '$lib/avif-support';
  import { display } from '$lib/dpr.svelte';
  import { clean, date, dateTime } from '$lib/format';
  import type { EmoteFieldsFragment } from '$lib/gql/graphql';
  import PaintedName from '$lib/cosmetics/PaintedName.svelte';
  import PickBox from '../PickBox.svelte';
  import { approvalChips, type Action, type Approvals, type Mode, type Reviewer } from '../queue';
  import OriginChips from './OriginChips.svelte';
  import QuickActions from './QuickActions.svelte';

  type Card = EmoteFieldsFragment & { approvals?: Approvals | null };
  type Props = {
    items: Card[];
    cur: string | null;
    /** The card shown in the inspector (aria-current). */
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
    onpick: (id: string, shift: boolean) => void;
    onact: (e: Card, a: Action) => void;
  };
  let { items, cur, inspected, picked, subscribers, busy, mode, reviewer, loading = false, el = $bindable(), onfocus, onopen, onpick, onact }: Props = $props();
</script>

<ul class="adm-sheet queue" bind:this={el} aria-label="Uploads" aria-describedby="queue-keys" aria-busy={loading}>
  {#each items as e (e.id)}
    {@const d = size(e)}
    <!-- The card is the sheet's one tab stop (the arrow keys move it); its tick and buttons stay reachable with Tab. -->
    <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_click_events_have_key_events, a11y_no_noninteractive_element_interactions -->
    <li class="adm-cell card" class:cur={e.id === cur} class:gone={busy === e.id} class:picked={picked.has(e.id)} data-card={e.id} tabindex={e.id === cur ? 0 : -1}
      aria-current={inspected === e.id ? 'true' : undefined}
      aria-label="{clean(e.name)}, by {clean(e.owner?.displayName) || 'unknown'}{picked.has(e.id) ? ', selected' : ''}"
      onfocus={() => onfocus(e.id)} onclick={(ev) => { if (!(ev.target as HTMLElement).closest('a, button, label, input')) onopen(e.id); }}>
      <PickBox class="tickbox" checked={picked.has(e.id)} label="Select {clean(e.name)}" onpick={(ev) => onpick(e.id, ev.shiftKey)} />
      <span class="quick"><QuickActions emote={e} {mode} {reviewer} busy={busy === e.id} onact={(a) => onact(e, a)} /></span>
      <span class="pic">
        {#if ready(e)}
          {@const shownW = Math.round((56 * d.width) / d.height)}
          {@const pic = pictureFor(e, display.dpr, false, shownW, avifSupported())}
          <img src={pic.src} srcset={pic.srcset} sizes={pic.srcset ? `${shownW}px` : undefined} width={d.width} height={d.height} alt="" loading="lazy" decoding="async" onerror={(ev) => avifFailed(ev, pic.fallback)} />
        {:else}
          <span class="ui-spinner" aria-hidden="true"></span>
        {/if}
      </span>
      <span class="nm" title={clean(e.name)}><bdi>{clean(e.name)}</bdi></span>
      <span class="sub">{#if e.owner}<PaintedName accountId={e.owner.id} name={e.owner.displayName} />{:else}Unknown{/if}</span>
      <span class="adm-flags fl">
        {#if e.owner && subscribers.has(e.owner.id)}<span class="on">Subscriber</span>{/if}
        {#if !ready(e)}<span>No files</span>{/if}
        {#if e.flags.private}<span class="on">Private</span>{/if}
        {#each approvalChips(e, false) as c (c.text)}<span class={c.tone}>{c.text}</span>{/each}
        {#if e.flags.zeroWidth}<span>Zero-width</span>{/if}
        {#if e.flags.wide}<span>Wide</span>{/if}
      </span>
      <span class="foot"><OriginChips emote={e} compact /><time class="adm-num when" datetime={e.createdAt} title={dateTime(e.createdAt)}>{date(e.createdAt)}</time></span>
    </li>
  {/each}
</ul>

<style>
  .queue { --cell: 172px; }
  @media (max-width: 639.98px) { .queue { --cell: 150px; } }
  .card { display: flex; flex-direction: column; height: 172px; padding: 8px 10px; gap: 1px; content-visibility: auto; contain-intrinsic-size: auto 172px; cursor: pointer; }
  .card :global(.tickbox) { position: absolute; top: 2px; left: 2px; z-index: 1; }
  .quick { position: absolute; top: 2px; right: 2px; z-index: 1; opacity: 0; transition: opacity var(--fast); }
  .card:hover .quick, .card:focus-within .quick, .card.cur .quick { opacity: 1; }
  @media (hover: none), (pointer: coarse) { .quick { opacity: 1; } }
  /* The picture gives way when the chips need room; name, uploader, flags and footer keep their lines. */
  .card .pic { flex: 0 1 72px; min-height: 0; overflow: hidden; margin: 22px 0 4px; }
  .card .nm, .card .sub, .card .fl, .card .foot { flex-shrink: 0; }
  .card .pic img { max-height: 56px; }
  .sub { display: flex; min-width: 0; font-size: var(--t-fine); }
  .fl { flex-wrap: nowrap; overflow: hidden; margin-top: 2px; font-size: 12px; min-height: 18px; }
  .foot { display: flex; align-items: center; gap: 6px; min-width: 0; margin-top: auto; }
  .when { margin-left: auto; color: var(--dim); font-size: 11px; white-space: nowrap; }
  .card.cur:not([aria-current]) { box-shadow: inset 0 0 0 1px var(--border-strong); }
  .card[aria-current] { box-shadow: inset 2px 0 0 var(--accent); background: var(--row-hover); }
  .card:focus-visible { outline: 2px solid var(--focus-ring); outline-offset: -2px; }
  .card.gone { opacity: .5; }
  .card.picked .nm { font-weight: 700; }
  .card.picked :global(.tickbox) { color: var(--accent-text); }
  @media (prefers-reduced-motion: reduce) { .quick { transition: none; } }
</style>
