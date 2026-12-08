<script lang="ts">
  // The verdicts on a card or a row, one click each: Approve (the accent check), Approve both
  // (quieter, and it says when personal use will be denied for a wide emote) and Reject. In the
  // personal-use queue Approve and Deny. `text` puts words on Approve and Reject (list rows);
  // otherwise all three are icon buttons with tooltips (grid cards). The rarer decisions are in
  // the inspector and focus view.
  import { ready } from '$lib/emote';
  import type { EmoteFieldsFragment } from '$lib/gql/graphql';
  import Icon from '$lib/components/Icon.svelte';
  import IconButton from '$lib/components/IconButton.svelte';
  import { clean } from '$lib/format';
  import { blockedReason, type Action, type Mode, type Reviewer } from '../queue';
  import { bothNote, verdictLabel, verdictsFor } from './actions';

  type Props = {
    emote: EmoteFieldsFragment;
    mode?: Mode;
    reviewer: Reviewer;
    busy?: boolean;
    text?: boolean;
    onact: (a: Action) => void;
  };
  let { emote, mode = 'main', reviewer, busy = false, text = false, onact }: Props = $props();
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
<span class="qa" class:text onclick={(ev) => ev.stopPropagation()}>
  {#if text}
    {#if v.negative}
      <button class="ui-btn ghost small neg" type="button" disabled={off(v.negative)} aria-label="{verdictLabel(v.negative, mode)} {name}" onclick={(ev) => go(ev, v.negative!)}>
        <Icon name="x" size={14} /><span>{short(v.negative)}</span>
      </button>
    {/if}
    {#if v.quiet}
      <IconButton class="qa-quiet" size="s" icon="user-plus" tip="top" label="{verdictLabel(v.quiet, mode)}{note ? ` (${note})` : ''}" disabled={off(v.quiet)} onclick={(ev: MouseEvent) => go(ev, v.quiet!)} />
    {/if}
    {#if v.primary}
      <button class="ui-btn secondary small pos" type="button" disabled={off(v.primary)} aria-label="{verdictLabel(v.primary, mode)} {name}" onclick={(ev) => go(ev, v.primary!)}>
        <Icon name="check" size={14} /><span>{short(v.primary)}</span>
      </button>
    {/if}
  {:else}
    {#if v.primary}<IconButton class="qa-ok" size="s" icon="check" tip="top" label="{verdictLabel(v.primary, mode)} {name}" disabled={off(v.primary)} onclick={(ev: MouseEvent) => go(ev, v.primary!)} />{/if}
    {#if v.quiet}<IconButton class="qa-quiet" size="s" icon="user-plus" tip="top" label="{verdictLabel(v.quiet, mode)}{note ? ` (${note})` : ''}" disabled={off(v.quiet)} onclick={(ev: MouseEvent) => go(ev, v.quiet!)} />{/if}
    {#if v.negative}<IconButton class="qa-no" size="s" icon={mode === 'personal' ? 'user-x' : 'x'} tip="top" label="{verdictLabel(v.negative, mode)} {name}" disabled={off(v.negative)} onclick={(ev: MouseEvent) => go(ev, v.negative!)} />{/if}
  {/if}
</span>

<style>
  .qa { display: inline-flex; align-items: center; gap: 2px; flex: none; }
  .qa.text { gap: 4px; }
  .qa :global(.qa-ok) { color: var(--text); }
  .qa :global(.qa-quiet) { color: var(--dim); }
  @media (hover: hover) { .qa :global(.qa-no:not(:disabled):hover) { color: var(--red); } }
  .qa :global(.ib:disabled) { opacity: .4; cursor: not-allowed; }
  .neg { color: var(--muted); }
  @media (hover: hover) { .neg:not(:disabled):hover { color: var(--red); } }
  .pos :global(svg) { color: var(--green); }
</style>
