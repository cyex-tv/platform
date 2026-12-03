<script lang="ts">
  // One step of the ladder: the months it starts at, what it gives (chips that open the badge or
  // paint), its state, how many hold it and wait for it, and Edit, Push now and a menu with Remove.
  // One compact row that wraps on a phone. The rail and its dot belong to the page's list.
  import Icon from '$lib/components/Icon.svelte';
  import Popover from '$lib/components/Popover.svelte';
  import BadgeIcon from '$lib/cosmetics/BadgeIcon.svelte';
  import PaintedName from '$lib/cosmetics/PaintedName.svelte';
  import { clean, count } from '$lib/format';
  import type { SubscriberRewardFieldsFragment } from '$lib/gql/graphql';
  import { pillText, stepLabel } from '../subscriber-rewards';

  type Props = {
    reward: SubscriberRewardFieldsFragment;
    canEdit: boolean;
    canRun: boolean;
    /** A run is queued or going: pushing waits for it. */
    running: boolean;
    marked?: boolean;
    onedit: () => void;
    onpush: () => void;
    onremove: () => void;
  };
  let { reward: r, canEdit, canRun, running, marked = false, onedit, onpush, onremove }: Props = $props();

  let menu = $state(false);
  // Pushing a step that isn't live launches it first, which needs the edit permission too.
  const mayPush = $derived(canRun && (r.state === 'LIVE' || canEdit));
  const href = (i: SubscriberRewardFieldsFragment['items'][number]) => (i.kind === 'BADGE' ? `/admin/cosmetics/badges?badge=${encodeURIComponent(i.id)}` : `/admin/cosmetics/paints?paint=${encodeURIComponent(i.id)}`);
  const pillTitle = $derived(r.state === 'SCHEDULED' ? 'Time in Europe/Berlin' : undefined);
</script>

<article class="card" class:marked aria-labelledby="h-{r.id}">
  <div class="top">
    <h3 id="h-{r.id}" class="months">{stepLabel(r.minMonths)}</h3>
    <span class="pill {r.state.toLowerCase()}" title={pillTitle}>{pillText(r)}</span>
    {#if r.state === 'LIVE' || r.holders || r.waiting}
      <span class="nums ui-num"><b>{count(r.holders)}</b> have it{#if r.waiting}&nbsp;·&nbsp;<b class="wait">{count(r.waiting)}</b> waiting{/if}</span>
    {/if}
    <span class="gap"></span>
    <div class="acts">
      {#if canEdit}<button class="ui-btn secondary small" type="button" onclick={onedit}><Icon name="pencil" size={14} />Edit</button>{/if}
      {#if mayPush}
        <button class="ui-btn secondary small" type="button" disabled={running || !r.items.length} title={running ? 'A run is going' : !r.items.length ? 'Nothing to give yet' : undefined} onclick={onpush}><Icon name="zap" size={14} />Push now</button>
      {/if}
      {#if canEdit}
        <Popover label="More for {stepLabel(r.minMonths)}" kind="menu" align="end" width="220px" sheet bind:open={menu}>
          {#snippet trigger(props)}
            <button class="ui-btn ghost small more" type="button" {...props} aria-label="More for {stepLabel(r.minMonths)}" title="More"><Icon name="more" size={16} /></button>
          {/snippet}
          <div class="menu">
            <button class="item danger" type="button" role="menuitem" tabindex="-1" onclick={() => { menu = false; onremove(); }}><Icon name="trash" size={14} /><span>Remove step</span></button>
          </div>
        </Popover>
      {/if}
    </div>
  </div>
  {#if r.items.length}
    <ul class="chips" aria-label="Gives">
      {#each r.items as i (i.kind + i.id)}
        <li>
          <a class="chip" href={href(i)} title="Open {clean(i.name)}">
            {#if i.kind === 'BADGE' && i.badge}<BadgeIcon badge={i.badge} size={20} />{/if}
            {#if i.kind === 'PAINT' && i.paint}<PaintedName name={clean(i.name)} paint={i.paint} />{:else}<span class="cn"><bdi>{clean(i.name)}</bdi></span>{/if}
          </a>
        </li>
      {/each}
    </ul>
  {:else}
    <p class="empty">Gives nothing yet. Edit the step to pick badges and paints.</p>
  {/if}
  {#if r.note}<p class="note"><bdi>{clean(r.note)}</bdi></p>{/if}
</article>

<style>
  .card { min-width: 0; padding: 8px 12px; border: 1px solid var(--border); border-radius: var(--radius-card, var(--radius)); background: var(--surface); display: grid; gap: 6px; transition: box-shadow var(--dur-hover, .15s), border-color var(--dur-hover, .15s); }
  .card.marked { border-color: var(--accent-border); box-shadow: 0 0 0 1px var(--accent-border), 0 0 0 4px var(--accent-wash); }
  .top { display: flex; flex-wrap: wrap; align-items: center; gap: 6px 12px; min-width: 0; min-height: var(--ctl-s, 32px); }
  .months { margin: 0; font-size: var(--t-ui); font-weight: 600; line-height: 1.3; min-width: 8.5em; }
  .pill { display: inline-flex; align-items: center; height: 20px; padding: 0 8px; border: 1px solid var(--border-strong); border-radius: var(--radius-pill, 999px); font-size: var(--t-fine); font-weight: 500; color: var(--muted); white-space: nowrap; }
  .pill.live { color: var(--green); border-color: color-mix(in srgb, var(--green) 45%, var(--border)); }
  .pill.scheduled { color: var(--accent-text); border-color: var(--accent-border); }
  .nums { font-size: var(--t-fine); color: var(--muted); white-space: nowrap; }
  .nums b { color: var(--text); font-weight: 600; }
  .nums .wait { color: var(--accent-text); }
  .gap { flex: 1 1 0; min-width: 0; }
  .acts { display: flex; flex-wrap: wrap; align-items: center; gap: 6px; }
  .more { width: var(--ctl-s, 32px); padding: 0; justify-content: center; }
  .chips { display: flex; flex-wrap: wrap; gap: 6px; margin: 0; padding: 0; list-style: none; min-width: 0; }
  .chip { display: inline-flex; align-items: center; gap: 6px; max-width: 100%; min-height: 28px; padding: 2px 10px 2px 6px; border: 1px solid var(--border); border-radius: var(--radius-pill, 999px); background: var(--elevated); color: var(--text); font-size: var(--t-small); font-weight: 500; text-decoration: none; min-width: 0; }
  .chip .cn { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .chip :global(.paint), .chip :global(bdi) { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .chip:focus-visible { outline: 2px solid var(--focus-ring); outline-offset: 1px; }
  @media (hover: hover) { .chip:hover { border-color: var(--border-strong); background: var(--surface-hover); } }
  .empty, .note { margin: 0; font-size: var(--t-fine); color: var(--dim); }
  .note { color: var(--muted); }
  .menu { display: grid; gap: 1px; }
  .item { display: flex; align-items: center; gap: 8px; width: 100%; min-height: 32px; padding: 0 8px; border: 0; border-radius: var(--radius); background: none; color: var(--text); font: inherit; font-size: var(--t-small); text-align: left; cursor: pointer; }
  .item.danger, .item.danger :global(svg) { color: var(--red); }
  .item:focus-visible { outline: 2px solid var(--focus-ring); outline-offset: -2px; }
  @media (hover: hover) { .item:hover { background: var(--surface-hover); } }
  @media (hover: none) and (pointer: coarse) { .item { min-height: 44px; } .chip { min-height: 36px; } }
  @media (prefers-reduced-motion: reduce) { .card { transition: none; } }
</style>
