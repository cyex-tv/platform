<script lang="ts">
  // The event's gift goals (ADR 0053): what an account unlocks by gifting subscriptions during the
  // event (a 1-year gift counts as 12). One compact card per goal, by gifts needed: how many
  // accounts reached it, the counting window and the badges and paints it gives. Add and Edit open
  // one dialog; Delete is a Confirm bubble and keeps what was given. Needs events.gift_goals; without
  // it the tab says so instead of showing an error.
  import { tick } from 'svelte';
  import { cosmeticName } from '$lib/cosmetics/site-name.svelte';
  import { gql } from '$lib/api';
  import { goalLabel, goalMessage, windowText } from '$lib/admin/gift-goals';
  import Icon from '$lib/components/Icon.svelte';
  import Problem from '$lib/components/Problem.svelte';
  import State from '$lib/components/State.svelte';
  import BadgeIcon from '$lib/cosmetics/BadgeIcon.svelte';
  import PaintedName from '$lib/cosmetics/PaintedName.svelte';
  import { forgetCatalog, loadCatalog, type Catalog } from '$lib/cosmetics/store.svelte';
  import { clean, count } from '$lib/format';
  import type { AdminEventFieldsFragment, EventGiftGoalFieldsFragment } from '$lib/gql/graphql';
  import { DELETE_EVENT_GIFT_GOAL, EVENT_GIFT_GOALS } from '$lib/queries';
  import Confirm from '$lib/tool/Confirm.svelte';
  import { loader } from '$lib/tool/loader.svelte';
  import { notify } from '$lib/tool/notices.svelte';
  import { canAny } from '$lib/tool/can-any';
  import GiftGoalDialog from './GiftGoalDialog.svelte';

  type Goal = EventGiftGoalFieldsFragment;
  let { event }: { event: AdminEventFieldsFragment } = $props();
  const canManage = canAny('events.manage', 'events.gift_goals');

  const L = loader(async ({ fetch }) => (canManage ? (await gql(EVENT_GIFT_GOALS, { eventId: event.id }, fetch)).eventGiftGoals : []));
  const goals = $derived(L.data ?? []);

  // The picker's catalog (staff see unreleased ones), asked for when the page is ready.
  let catalog = $state<Catalog | null>(null);
  let catalogFailed = $state(false);
  async function loadPicks() {
    catalogFailed = false;
    try {
      forgetCatalog();
      catalog = await loadCatalog({ unreleased: true });
    } catch {
      catalogFailed = true;
    }
  }
  $effect(() => {
    if (canManage) void loadPicks();
  });

  let dialog = $state<GiftGoalDialog>();
  let marked = $state<string | null>(null);
  const edit = (g: Goal | null) => dialog?.start(g);
  async function saved(g: Goal) {
    await L.reload();
    await tick();
    marked = g.id;
    document.getElementById(`goal-${g.id}`)?.scrollIntoView({ block: 'nearest' });
    setTimeout(() => (marked === g.id ? (marked = null) : null), 2400);
    const here = document.activeElement;
    if (!here || here === document.body || !here.isConnected) document.querySelector<HTMLElement>(`#goal-${g.id} button`)?.focus();
  }

  let removing = $state<string | null>(null);
  async function remove(g: Goal) {
    const at = goals.findIndex((x) => x.id === g.id);
    const next = goals[at + 1] ?? goals[at - 1];
    removing = g.id;
    try {
      await gql(DELETE_EVENT_GIFT_GOAL, { id: g.id });
      await L.reload();
      await tick();
      (next ? document.querySelector<HTMLElement>(`#goal-${next.id} button`) : document.querySelector<HTMLElement>('.empty button'))?.focus();
    } catch (err) {
      notify(goalMessage(err), true);
      void L.reload();
    } finally {
      removing = null;
    }
  }

  const href = (i: Goal['items'][number]) => (i.kind === 'BADGE' ? `/admin/cosmetics/badges?badge=${encodeURIComponent(i.id)}` : `/admin/cosmetics/paints?paint=${encodeURIComponent(i.id)}`);
</script>

<section class="adm-flat" aria-labelledby="gg-h">
  <div class="head">
    <h2 class="adm-label" id="gg-h">Gift goals{#if L.data && goals.length} <span class="n ui-num">{count(goals.length)}</span>{/if}</h2>
    {#if canManage && L.data && goals.length}<button class="ui-btn primary small" type="button" onclick={() => edit(null)}><Icon name="plus" size={15} />Add goal</button>{/if}
  </div>
  <p class="ui-hint">Accounts that gift subscriptions during the event unlock badges and paints. A 1-year gift counts as 12, and anonymous gifts count. If a gift is refunded, only what its goals gave is taken back.</p>

  {#if !canManage}
    <State title="Gift goals need the events.gift_goals permission.">Ask someone who has it to set them up.</State>
  {:else if L.data === null && L.error}
    <Problem cause={L.cause ?? 'server'} home={null} onretry={() => L.reload()} />
  {:else if L.data === null}
    <ul class="list sk" aria-label="Loading gift goals" aria-busy="true">
      {#each Array(2) as _, i (i)}<li class="card"><span class="s1"></span><span class="s2"></span></li>{/each}
    </ul>
  {:else if !goals.length}
    <div class="empty">
      <h3>No gift goals yet</h3>
      <p class="ui-hint">Pick badges and paints, and how many gifts unlock them. Everyone who already gifted that many in the window gets them at once.</p>
      <button class="ui-btn primary" type="button" onclick={() => edit(null)}><Icon name="plus" size={15} />Add the first goal</button>
    </div>
  {:else}
    <ol class="list" aria-label="Gift goals">
      {#each goals as g (g.id)}
        <li id="goal-{g.id}" class="card" class:marked={marked === g.id}>
          <div class="top">
            <h3 class="gifts">{goalLabel(g.giftsNeeded)}</h3>
            <span class="win ui-num" title="Gifts paid inside this window count">{windowText(g.countsFrom, g.countsUntil)}</span>
            <span class="nums ui-num"><b>{count(g.reached)}</b> {g.reached === 1 ? 'account has' : 'accounts have'} it</span>
            <span class="gap"></span>
            <div class="acts">
              <button class="ui-btn secondary small" type="button" onclick={() => edit(g)}><Icon name="pencil" size={14} />Edit</button>
              <Confirm small label="Delete" confirm="Click again: Keeps what was given" busy={removing === g.id} onconfirm={() => remove(g)} />
            </div>
          </div>
          {#if g.items.length}
            <ul class="chips" aria-label="Gives">
              {#each g.items as i (i.kind + i.id)}
                <li>
                  <a class="chip" href={href(i)} title="Open {clean(cosmeticName(i))}">
                    {#if i.kind === 'BADGE' && i.badge}<BadgeIcon badge={i.badge} size={20} />{/if}
                    {#if i.kind === 'PAINT' && i.paint}<PaintedName name={clean(cosmeticName(i))} paint={i.paint} />{:else}<span class="cn"><bdi>{clean(cosmeticName(i))}</bdi></span>{/if}
                  </a>
                </li>
              {/each}
            </ul>
          {:else}
            <p class="note">Gives nothing yet. Edit the goal to pick badges and paints.</p>
          {/if}
          {#if g.note}<p class="note"><bdi>{clean(g.note)}</bdi></p>{/if}
        </li>
      {/each}
    </ol>
  {/if}
</section>

{#if canManage}
  <GiftGoalDialog bind:this={dialog} {event} {goals} {catalog} {catalogFailed} onsaved={saved} />
{/if}

<style>
  .head { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 8px; }
  .head .adm-label { margin: 0; }
  .n { margin-left: 6px; font-family: var(--font-mono); color: var(--dim); }
  .ui-hint { margin: 0; }
  .list { display: grid; gap: 8px; margin: 0; padding: 0; list-style: none; }
  .card { min-width: 0; padding: 8px 12px; border: 1px solid var(--border); border-radius: var(--radius-card, var(--radius)); background: var(--surface); display: grid; gap: 6px; transition: box-shadow var(--fast), border-color var(--fast); }
  .card.marked { border-color: var(--accent-border); box-shadow: 0 0 0 1px var(--accent-border), 0 0 0 4px var(--accent-wash); }
  .top { display: flex; flex-wrap: wrap; align-items: center; gap: 6px 12px; min-width: 0; min-height: var(--ctl-s, 32px); }
  .gifts { margin: 0; font-size: var(--t-ui); font-weight: 600; line-height: 1.3; min-width: 6em; }
  .win { font-size: var(--t-fine); color: var(--muted); white-space: nowrap; }
  .nums { font-size: var(--t-fine); color: var(--muted); }
  .nums b { color: var(--text); font-weight: 600; }
  .gap { flex: 1 1 0; min-width: 0; }
  .acts { display: flex; flex-wrap: wrap; align-items: center; gap: 6px; }
  /* On a phone the actions always take their own row, so every card wraps the same way. */
  @media (max-width: 639.98px) {
    .gap { display: none; }
    .acts { flex: 1 1 100%; }
  }
  .chips { display: flex; flex-wrap: wrap; gap: 6px; margin: 0; padding: 0; list-style: none; min-width: 0; }
  .chip { display: inline-flex; align-items: center; gap: 6px; max-width: 100%; min-height: var(--ctl-s, 32px); padding: 2px 10px 2px 6px; border: 1px solid var(--border); border-radius: var(--radius-btn); background: var(--elevated); color: var(--text); font-size: var(--t-small); font-weight: 500; text-decoration: none; min-width: 0; }
  .chip .cn { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .chip :global(.paint), .chip :global(bdi) { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .chip:focus-visible { outline: 2px solid var(--focus-ring); outline-offset: 1px; }
  @media (hover: hover) { .chip:hover { border-color: var(--border-strong); background: var(--surface-hover); } }
  :global(html[data-input='touch']) .chip { min-height: 36px; }
  .note { margin: 0; font-size: var(--t-fine); color: var(--muted); }
  .empty { display: grid; justify-items: start; gap: 8px; padding: 16px; border: 1px dashed var(--border-strong); border-radius: var(--radius-card, var(--radius)); }
  .empty h3 { margin: 0; font-size: var(--t-ui); font-weight: 600; }
  .sk .card { min-height: 64px; align-content: center; }
  .sk .s1, .sk .s2 { display: block; height: 10px; border-radius: var(--radius-sm); background: var(--elevated-2); }
  .sk .s1 { width: 30%; }
  .sk .s2 { width: 55%; }
  @media (prefers-reduced-motion: reduce) { .card { transition: none; } }
</style>
