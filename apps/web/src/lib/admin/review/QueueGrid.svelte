<script lang="ts">
  // Grid: a contact sheet of cards (picture, name, uploader in their paint, an animation's frames,
  // flags, origin, date) sharing hairlines. Each card has its verdicts along its foot (Deny, Approve both, Approve),
  // always shown, and a tick at its top left for bulk actions. The focused card is the sheet's one tab stop; the page moves it with
  // the arrow keys and opens it with Enter.
  import { avifFailed, pictureFor, ready, size } from '$lib/emote';
  import { avifSupported } from '$lib/avif-support';
  import { display } from '$lib/dpr.svelte';
  import { clean, date, dateTime } from '$lib/format';
  import PaintedName from '$lib/cosmetics/PaintedName.svelte';
  import PickBox from '../PickBox.svelte';
  import { approvalChips, type Action, type Mode, type Reviewer } from '../queue';
  import { cardClick, noTextRange, type Pick } from './pick';
  import OriginChips from './OriginChips.svelte';
  import { framesText, type Card } from './queue-state';
  import QuickActions from './QuickActions.svelte';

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
    onpick: (id: string, how: Pick) => void;
    onact: (e: Card, a: Action) => void;
  };
  let { items, cur, inspected, picked, subscribers, busy, mode, reviewer, loading = false, el = $bindable(), onfocus, onopen, onpick, onact }: Props = $props();
</script>

<ul class="adm-sheet queue" bind:this={el} aria-label="Uploads" aria-describedby="queue-keys" aria-busy={loading}>
  {#each items as e (e.id)}
    {@const d = size(e)}
    {@const frames = framesText(e)}
    <!-- The card is the sheet's one tab stop (the arrow keys move it); its tick and buttons stay reachable with Tab. -->
    <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_click_events_have_key_events, a11y_no_noninteractive_element_interactions -->
    <li class="adm-cell card" class:cur={e.id === cur} class:gone={busy === e.id} class:picked={picked.has(e.id)} data-card={e.id} tabindex={e.id === cur ? 0 : -1}
      aria-current={inspected === e.id ? 'true' : undefined}
      aria-label="{clean(e.name)}, by {clean(e.owner?.displayName) || 'unknown'}{picked.has(e.id) ? ', selected' : ''}"
      onfocus={() => onfocus(e.id)} onmousedown={noTextRange} onclick={(ev) => cardClick(ev, e.id, onopen, onpick)}>
      <PickBox class="tickbox" checked={picked.has(e.id)} label="Select {clean(e.name)}" onpick={(ev) => onpick(e.id, ev.shiftKey ? 'range' : 'toggle')} />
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
        {#if frames}<span>{frames}</span>{/if}
        {#if e.owner && subscribers.has(e.owner.id)}<span class="on">Subscriber</span>{/if}
        {#if !ready(e)}<span>No files</span>{/if}
        {#if e.flags.private}<span class="on">Private</span>{/if}
        {#each approvalChips(e, false) as c (c.text)}<span class={c.tone}>{c.text}</span>{/each}
        {#if e.flags.zeroWidth}<span>Zero-width</span>{/if}
        {#if e.flags.wide}<span>Wide</span>{/if}
      </span>
      <span class="foot"><OriginChips emote={e} compact /><time class="adm-num when" datetime={e.createdAt} title={dateTime(e.createdAt)}>{date(e.createdAt)}</time></span>
      <span class="quick"><QuickActions emote={e} {mode} {reviewer} busy={busy === e.id} card onact={(a) => onact(e, a)} /></span>
    </li>
  {/each}
</ul>

<style>
  .queue { --cell: 204px; }
  @media (max-width: 639.98px) { .queue { --cell: 160px; } }
  .card { display: flex; flex-direction: column; height: 236px; padding: 8px 10px; gap: 1px; content-visibility: auto; contain-intrinsic-size: auto 236px; cursor: pointer; }
  .card :global(.tickbox) { position: absolute; top: 2px; left: 2px; z-index: 1; }
  .quick { flex-shrink: 0; margin-top: 6px; }
  :global(html[data-input='touch']) .card { height: 248px; contain-intrinsic-size: auto 248px; }
  .card { scroll-margin-bottom: 72px; } /* clear of the bar at the foot */
  /* 236px fits the picture plus name, uploader, flags the one-line origin footer and the verdicts; nothing shrinks. */
  .card .pic { flex: none; height: 72px; margin: 22px 0 4px; }
  .card .nm, .card .sub, .card .fl, .card .foot { flex-shrink: 0; }
  .card .pic img { max-height: 56px; }
  .sub { display: flex; min-width: 0; font-size: var(--t-fine); }
  .fl { flex-wrap: nowrap; overflow: hidden; margin-top: 2px; font-size: 12px; min-height: 18px; }
  .foot { display: flex; align-items: center; gap: 6px; min-width: 0; margin-top: auto; }
  .when { flex: none; margin-left: auto; color: var(--dim); font-size: 11px; white-space: nowrap; }
  .card.cur:not([aria-current]) { box-shadow: inset 0 0 0 1px var(--border-strong); }
  /* Picked is the fill; the one in the inspector has an even ring (admin.css) on a neutral ground. */
  .card[aria-current] { background: var(--surface-hover); }
  .card.picked { background: var(--accent-dim); }
  .card:focus-visible { outline: 2px solid var(--focus-ring); outline-offset: -2px; }
  .card.gone { opacity: .5; }
  .card.picked .nm { font-weight: 700; }
  .card.picked :global(.tickbox) { color: var(--accent-text); }
</style>
