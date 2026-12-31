<script lang="ts">
  // The verdicts for one upload, in one row that never wraps: Deny listing and Delete on the left; on the right
  // More (the rarer single decisions), the quieter "Approve both" and the primary Approve. In the
  // personal-use queue: Deny, Delete and Approve. Narrow bars drop the labels of the quieter buttons
  // (each keeps its name as tooltip and aria-label). An emote "Approve both" can't fully approve
  // (wider than 3:1) says so on a line above the buttons. With `keys`, each button shows its key.
  import { ready } from '$lib/emote';
  import type { EmoteFieldsFragment } from '$lib/gql/graphql';
  import Icon, { type IconName } from '$lib/components/Icon.svelte';
  import Popover from '$lib/components/Popover.svelte';
  import { blockedReason, type Action, type Mode, type Reviewer } from '../queue';
  import { bothNote, keyOf, verdictHint, verdictLabel, verdictsFor } from './actions';

  type Props = {
    emote: EmoteFieldsFragment;
    mode?: Mode;
    reviewer: Reviewer;
    busy?: boolean;
    /** Show each action's key on its button (pointer devices only). */
    keys?: boolean;
    onact: (a: Action) => void;
  };
  let { emote, mode = 'main', reviewer, busy = false, keys = false, onact }: Props = $props();

  const v = $derived(verdictsFor(mode, reviewer));
  const isReady = $derived(ready(emote));
  const note = $derived(v.quiet === 'both' ? bothNote(emote) : null);
  let moreOpen = $state(false);

  const ICON: Record<Action, IconName> = { listing: 'check', both: 'check-check', personal: 'user', 'deny-listing': 'eye-off', 'deny-personal': 'user-x', delete: 'trash' };
  // An approval needs the files processed; a denial or a deletion doesn't.
  const off = (a: Action) => busy || !!blockedReason(a, emote) || (!a.startsWith('deny') && a !== 'delete' && !isReady);
  const title = (a: Action) => blockedReason(a, emote) ?? verdictHint(a, mode);
  function pick(a: Action) {
    moreOpen = false;
    onact(a);
  }
</script>

<div class="vb">
  {#if note}<p class="note" role="note"><Icon name="user-x" size={13} />{note}</p>{/if}
  <div class="row">
    {#if v.negative}
      <button class="ui-btn secondary neg" type="button" disabled={off(v.negative)} title={title(v.negative)} aria-label={verdictLabel(v.negative, mode)} onclick={() => onact(v.negative!)}>
        <Icon name={ICON[v.negative]} size={15} /><span class="lb">{verdictLabel(v.negative, mode)}</span>{#if keys}<kbd>{keyOf(v.negative, mode)}</kbd>{/if}
      </button>
    {/if}
    {#if v.remove}
      <button class="ui-btn danger del" type="button" disabled={off(v.remove)} title="{verdictLabel(v.remove, mode)}. {title(v.remove)}{keys ? ` (${keyOf(v.remove, mode)})` : ''}" aria-label={verdictLabel(v.remove, mode)} onclick={() => onact(v.remove!)}><Icon name={ICON[v.remove]} size={15} /></button>
    {/if}
    <span class="gap"></span>
    {#if v.more.length}
      <Popover label="More verdicts" kind="menu" align="end" width="260px" sheet bind:open={moreOpen}>
        {#snippet trigger(props)}
          <button class="ui-btn ghost more" type="button" {...props} aria-label="More verdicts" title="More verdicts" disabled={busy}><Icon name="more" size={16} /></button>
        {/snippet}
        <div class="menu">
          {#each v.more as a (a)}
            <button class="item" type="button" role="menuitem" tabindex="-1" disabled={off(a)} title={blockedReason(a, emote) ?? undefined} onclick={() => pick(a)}>
              <Icon name={ICON[a]} size={14} /><span class="it"><span>{verdictLabel(a, mode)}</span><span class="ih">{blockedReason(a, emote) ?? verdictHint(a, mode)}</span></span>
              {#if keys}<kbd>{keyOf(a, mode)}</kbd>{/if}
            </button>
          {/each}
        </div>
      </Popover>
    {/if}
    {#if v.quiet}
      <button class="ui-btn secondary quiet" type="button" disabled={off(v.quiet)} title={note ?? title(v.quiet)} aria-label={verdictLabel(v.quiet, mode)} aria-describedby={undefined} onclick={() => onact(v.quiet!)}>
        <Icon name={ICON[v.quiet]} size={15} /><span class="lb">{verdictLabel(v.quiet, mode)}</span>{#if keys}<kbd>{keyOf(v.quiet, mode)}</kbd>{/if}
      </button>
    {/if}
    {#if v.primary}
      <button class="ui-btn primary prim" type="button" disabled={off(v.primary)} title={title(v.primary)} aria-label={verdictLabel(v.primary, mode)} onclick={() => onact(v.primary!)}>
        <Icon name="check" size={15} /><span class="plb">{verdictLabel(v.primary, mode)}</span>{#if keys}<kbd>{keyOf(v.primary, mode)}</kbd>{/if}
      </button>
    {/if}
  </div>
</div>

<style>
  .vb { display: grid; gap: 6px; min-width: 0; container-type: inline-size; }
  .note { display: flex; align-items: center; gap: 6px; margin: 0; font-size: var(--t-fine); color: var(--muted); }
  .note :global(svg) { flex: none; color: var(--yellow); }
  .row { display: flex; flex-wrap: nowrap; align-items: center; gap: 6px; min-width: 0; }
  .gap { flex: 1; min-width: 0; }
  .row > :global(*:not(.gap)) { flex: none; }
  .row .ui-btn { white-space: nowrap; }
  /* A filled button beside the solid Approve: an outline alone looks smaller at the same height. */
  .quiet { background: var(--surface-2); }
  kbd { margin-left: 2px; padding: 0 4px; min-width: 16px; border: 1px solid var(--border-strong); border-radius: var(--radius-sm); font-family: var(--font-mono); font-size: 11px;
    line-height: 16px; text-align: center; color: inherit; opacity: .75; }
  :global(html[data-input='touch']) kbd { display: none; }
  .more, .del { width: var(--ctl-h, 32px); padding: 0; justify-content: center; }
  /* No room for the keys beside Delete: the line above the queue names them, and so do the hints. */
  @container (max-width: 560px) { .row > .ui-btn kbd { display: none; } }
  /* Narrow: the quieter buttons go to icons; the primary keeps its word. */
  @container (max-width: 380px) {
    .lb, .row .neg kbd, .row .quiet kbd { display: none; }
    .neg, .quiet { width: var(--ctl-h, 32px); padding: 0; justify-content: center; }
  }

  .menu { display: grid; gap: 1px; }
  .item { display: flex; align-items: center; gap: 9px; min-height: 40px; padding: 4px 8px; border: 0; border-radius: var(--radius); background: none; color: var(--text);
    font: inherit; font-size: var(--t-small); text-align: left; cursor: pointer; transition: background-color var(--fast); }
  .item :global(svg) { flex: none; color: var(--muted); }
  .item:disabled { opacity: .5; cursor: not-allowed; }
  .it { display: grid; flex: 1; min-width: 0; }
  .ih { font-size: 12px; color: var(--dim); }
  .item kbd { margin-left: auto; }
  .item:focus-visible { outline: 2px solid var(--focus-ring); outline-offset: -2px; }
  .item:active { opacity: .6; transition: none; }
  @media (hover: hover) { .item:not(:disabled):hover { background: var(--row-hover); } }
</style>
