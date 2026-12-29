<script lang="ts">
  // One step of the ladder: the months it starts at, what it gives (chips that open the badge or
  // paint), its state, how many hold it and wait for it, and Edit, Push now and Remove (a Confirm bubble, as on the shop pages).
  // One compact row that wraps on a phone. The rail and its dot belong to the page's list.
  import Icon from '$lib/components/Icon.svelte';
  import { cosmeticName } from '$lib/cosmetics/site-name.svelte';
  import IconButton from '$lib/components/IconButton.svelte';
  import BadgeIcon from '$lib/cosmetics/BadgeIcon.svelte';
  import PaintedName from '$lib/cosmetics/PaintedName.svelte';
  import { clean, count } from '$lib/format';
  import type { SubscriberRewardFieldsFragment } from '$lib/gql/graphql';
  import Confirm from '$lib/tool/Confirm.svelte';
  import { berlinDate, endsInText, lastDay, pillText, stepLabel } from '../subscriber-rewards';

  type Props = {
    reward: SubscriberRewardFieldsFragment;
    canEdit: boolean;
    canRun: boolean;
    /** A run is queued or going: pushing waits for it. */
    running: boolean;
    marked?: boolean;
    removing?: boolean;
    /** The page clock, for "Ends in 3 d". */
    now?: number;
    ending?: boolean;
    /** The item (`BADGE:id`) whose hide toggle is saving. */
    hiding?: string | null;
    onhide?: (item: SubscriberRewardFieldsFragment['items'][number], hidden: boolean) => void;
    onedit: () => void;
    onpush: () => void;
    onend: () => void;
    onremove: () => void;
  };
  let { reward: r, canEdit, canRun, running, marked = false, removing = false, now = Date.now(), ending = false, hiding = null, onhide = () => {}, onedit, onpush, onend, onremove }: Props = $props();

  // Pushing a step that isn't live launches it first, which needs the edit permission too.
  // aria-disabled, not disabled: focus stays on the button when a run starts from its dialog.
  const blocked = $derived(running || !r.items.length);
  const mayPush = $derived(canRun && (r.state === 'LIVE' || canEdit));
  const href = (i: SubscriberRewardFieldsFragment['items'][number]) => (i.kind === 'BADGE' ? `/admin/cosmetics/badges?badge=${encodeURIComponent(i.id)}` : `/admin/cosmetics/paints?paint=${encodeURIComponent(i.id)}`);
  const over = $derived(r.state === 'ENDED');
  // A step with an end shows its window in the pill: "Live 2026/12/01 → 2026/12/31".
  // An ended one says when: "Ended 2026/11/30".
  const last = $derived(lastDay(r.endsAt));
  const pill = $derived(!last ? pillText(r) : over ? `Ended ${last}` : r.state === 'LIVE' && r.launchedAt ? `Live ${berlinDate(r.launchedAt)} → ${last}` : `${pillText(r)} → ${last}`);
  const left = $derived(r.endsAt && !over ? endsInText(r.endsAt, now) : null);
  const mayEnd = $derived(canEdit && (r.state === 'LIVE' || r.state === 'SCHEDULED'));
  const pillTitle = $derived(r.state === 'SCHEDULED' ? 'Time in Europe/Berlin' : undefined);
</script>

<article class="card" class:over class:marked aria-labelledby="h-{r.id}">
  <div class="top">
    <h3 id="h-{r.id}" class="months">{stepLabel(r.minMonths)}</h3>
    <span class="pill {r.state.toLowerCase()}" title={left ? `${pillTitle ?? 'Time in Europe/Berlin'}. ${left}` : pillTitle}>{pill}</span>
    {#if r.state === 'LIVE' || r.state === 'ENDED' || r.holders || r.waiting}
      <span class="nums ui-num"><b>{count(r.holders)}</b> have it{#if r.waiting}&nbsp;·&nbsp;<b class="wait">{count(r.waiting)}</b> waiting{/if}</span>
    {/if}
    <span class="gap"></span>
    <div class="acts">
      {#if canEdit}<button class="ui-btn secondary small" type="button" aria-label="Edit {stepLabel(r.minMonths)}" onclick={onedit}><Icon name="pencil" size={14} />Edit</button>{/if}
      {#if mayEnd}<Confirm small tone="plain" label="End now" name={stepLabel(r.minMonths)} confirm="Click again: Stops giving it now" busy={ending} onconfirm={onend} />{/if}
      {#if mayPush && !over}
        <button class="ui-btn secondary small" class:idle={blocked} type="button" aria-disabled={blocked} aria-label="Push now {stepLabel(r.minMonths)}" title={running ? 'A run is going' : !r.items.length ? 'Nothing to give yet' : undefined} onclick={() => !blocked && onpush()}><Icon name="zap" size={14} />Push now</button>
      {/if}
      {#if canEdit}<Confirm small label="Delete" name={stepLabel(r.minMonths)} confirm="Click again: Keeps what was given" busy={removing} onconfirm={onremove} />{/if}
    </div>
  </div>
  {#if r.items.length}
    <ul class="chips" aria-label="Gives">
      {#each r.items as i (i.kind + i.id)}
        <li class="item">
          <a class="chip" class:hidden={i.hiddenInHub} href={href(i)} title="Open {clean(cosmeticName(i))}">
            {#if i.kind === 'BADGE' && i.badge}<BadgeIcon badge={i.badge} size={20} />{/if}
            {#if i.kind === 'PAINT' && i.paint}<PaintedName name={clean(cosmeticName(i))} paint={i.paint} />{:else}<span class="cn"><bdi>{clean(cosmeticName(i))}</bdi></span>{/if}
            {#if i.hiddenInHub}<span class="tag">Hidden</span>{/if}
          </a>
          {#if canEdit}
            <IconButton size="s" icon={i.hiddenInHub ? 'eye-off' : 'eye'} label={`${i.hiddenInHub ? 'Show in Monthly cosmetics' : 'Hide from Monthly cosmetics'}: ${clean(cosmeticName(i))}`} pressed={!!i.hiddenInHub} disabled={hiding === i.kind + i.id} onclick={() => onhide(i, !i.hiddenInHub)} />
          {/if}
        </li>
      {/each}
    </ul>
  {:else}
    <p class="empty">Gives nothing yet. Edit the step to pick badges and paints.</p>
  {/if}
  {#if r.note}<p class="note"><bdi>{clean(r.note)}</bdi></p>{/if}
</article>

<style>
  .card { min-width: 0; padding: 8px 12px; border: 1px solid var(--border); border-radius: var(--radius-card, var(--radius)); background: var(--surface); display: grid; gap: 6px; transition: box-shadow var(--fast), border-color var(--fast); }
  .card.marked { border-color: var(--accent-border); box-shadow: 0 0 0 1px var(--accent-border), 0 0 0 4px var(--accent-wash); }
  .top { display: flex; flex-wrap: wrap; align-items: center; gap: 6px 12px; min-width: 0; min-height: var(--ctl-s, 32px); }
  .months { margin: 0; font-size: var(--t-ui); font-weight: 600; line-height: 1.3; min-width: 8.5em; }
  .pill { display: inline-flex; align-items: center; height: 20px; padding: 0 8px; border: 1px solid var(--border-strong); border-radius: var(--radius-pill, 999px); font-size: var(--t-fine); font-weight: 500; color: var(--muted); white-space: nowrap; }
  .pill.live { color: var(--green); border-color: color-mix(in srgb, var(--green) 45%, var(--border)); }
  .pill.ended { color: var(--dim); }
  .pill.scheduled { color: var(--accent-text); border-color: var(--accent-border); }
  .nums { font-size: var(--t-fine); color: var(--muted); white-space: nowrap; }
  .nums b { color: var(--text); font-weight: 600; }
  .nums .wait { color: var(--accent-text); }
  .card.over { background: transparent; }
  .gap { flex: 1 1 0; min-width: 0; }
  .ui-btn.idle { opacity: .5; cursor: not-allowed; }
  /* On a narrow card the buttons wrap onto their own line, still on the right. */
  .acts { display: flex; flex-wrap: wrap; align-items: center; gap: 6px; margin-left: auto; }
  .chips { display: flex; flex-wrap: wrap; gap: 6px; margin: 0; padding: 0; list-style: none; min-width: 0; }
  .chip { display: inline-flex; align-items: center; gap: 6px; max-width: 100%; min-height: var(--ctl-s, 32px); padding: 2px 10px 2px 6px; border: 1px solid var(--border); border-radius: var(--radius-btn); background: var(--elevated); color: var(--text); font-size: var(--t-small); font-weight: 500; text-decoration: none; min-width: 0; }
  .item { display: inline-flex; align-items: center; gap: 2px; max-width: 100%; min-width: 0; }
  .chip.hidden { color: var(--muted); border-style: dashed; }
  .tag { flex: none; font-size: var(--t-fine); font-weight: 500; color: var(--dim); }
  .chip .cn { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .chip :global(.paint), .chip :global(bdi) { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .chip:focus-visible { outline: 2px solid var(--focus-ring); outline-offset: 1px; }
  @media (hover: hover) { .chip:hover { border-color: var(--border-strong); background: var(--surface-hover); } }
  .empty, .note { margin: 0; font-size: var(--t-fine); color: var(--dim); }
  .note { color: var(--muted); }
  :global(html[data-input='touch']) .chip { min-height: 36px; }
  @media (prefers-reduced-motion: reduce) { .card { transition: none; } }
</style>
