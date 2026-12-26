<script lang="ts">
  // The verdicts on a card or a row, one click each: Approve (the accent check), Approve both
  // (quieter, and it says when personal use will be denied for a wide emote) and Reject. In the
  // personal-use queue Approve and Deny. Always in the same order: Reject, Approve both, Approve.
  // `card` is the short form that fills a grid card's width ("Both", Reject as a cross). The
  // rarer decisions are in the inspector and focus view.
  import { ready } from '$lib/emote';
  import type { EmoteFieldsFragment } from '$lib/gql/graphql';
  import Icon from '$lib/components/Icon.svelte';
  import { clean } from '$lib/format';
  import { blockedReason, type Action, type Mode, type Reviewer } from '../queue';
  import { bothNote, verdictHint, verdictLabel, verdictsFor } from './actions';

  type Props = {
    emote: EmoteFieldsFragment;
    mode?: Mode;
    reviewer: Reviewer;
    busy?: boolean;
    card?: boolean;
    onact: (a: Action) => void;
  };
  let { emote, mode = 'main', reviewer, busy = false, card = false, onact }: Props = $props();
  const v = $derived(verdictsFor(mode, reviewer));
  const isReady = $derived(ready(emote));
  const note = $derived(v.quiet === 'both' ? bothNote(emote) : null);
  const off = (a: Action) => busy || !!blockedReason(a, emote) || (a !== 'reject' && !a.startsWith('deny') && !isReady);
  const name = $derived(clean(emote.name));
  // Row buttons say just Approve, Reject or Deny: the tab says what is decided (the full name is the aria-label).
  const short = (a: Action) => (a === 'reject' ? 'Reject' : a.startsWith('deny') ? 'Deny' : 'Approve');
  const go = (ev: MouseEvent, a: Action) => {
    ev.stopPropagation();
    onact(a);
  };
</script>

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<span class="qa" class:card onclick={(ev) => ev.stopPropagation()}>
  {#if v.negative}
    <button class="ui-btn {card ? 'secondary' : 'ghost'} small neg" type="button" disabled={off(v.negative)} aria-label="{verdictLabel(v.negative, mode)} {name}" title={verdictLabel(v.negative, mode)} onclick={(ev) => go(ev, v.negative!)}>
      <Icon name="x" size={14} /><span class="w">{short(v.negative)}</span>
    </button>
  {/if}
  {#if v.quiet}
    <button class="ui-btn secondary small quiet" type="button" disabled={off(v.quiet)} aria-label="{verdictLabel(v.quiet, mode)}{note ? ` (${note})` : ''}" title={note ?? verdictHint(v.quiet, mode)} onclick={(ev) => go(ev, v.quiet!)}>
      <Icon name="check-check" size={14} /><span>{card ? 'Both' : verdictLabel(v.quiet, mode)}</span>
    </button>
  {/if}
  {#if v.primary}
    <button class="ui-btn secondary small pos" type="button" disabled={off(v.primary)} aria-label="{verdictLabel(v.primary, mode)} {name}" title={verdictHint(v.primary, mode)} onclick={(ev) => go(ev, v.primary!)}>
      <Icon name="check" size={14} /><span>{short(v.primary)}</span>
    </button>
  {/if}
</span>

<style>
  .qa { display: inline-flex; align-items: center; justify-content: flex-end; gap: 6px; flex: none; }
  .neg { color: var(--muted); }
  @media (hover: hover) { .neg:not(:disabled):hover { color: var(--red); } }
  .pos :global(svg) { color: var(--green); }
  .card { display: flex; gap: 4px; width: 100%; }
  .card .ui-btn { padding: 0 8px; gap: 5px; }
  .card .neg { flex: none; width: var(--ctl-s, 32px); padding: 0; }
  .card .neg .w, .card .quiet :global(svg) { display: none; }
  .card .pos { flex: 1; }
  @media (max-width: 639.98px) {
    .card .ui-btn { padding: 0 6px; }
    .card .pos { min-width: 0; }
    .card .pos :global(svg) { display: none; }
  }
</style>
