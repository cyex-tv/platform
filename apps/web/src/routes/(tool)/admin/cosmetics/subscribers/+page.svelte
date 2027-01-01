<script lang="ts">
  // Admin: Cosmetics, Subscribers (ADR 0050). A "reward" bundles existing badges and paints and
  // gives them to subscribers in their Nth month of total subscribed time (a month is 30 days, not
  // in a row; subscribing starts month 1, ADR 0061); one reward per month step. From the top: a summary strip (running subscribers, the next
  // and last run, who waits, Run now), the ladder of steps, and the last 10 runs. Badges and
  // paints are made with their own tools; this page only picks, bundles and gives them out.
  import { onMount, tick, untrack } from 'svelte';
  import { page as route } from '$app/state';
  import { gql } from '$lib/api';
  import Bar from '$lib/admin/ui/Bar.svelte';
  import StepCard from '$lib/admin/subscribers/StepCard.svelte';
  import StepDialog from '$lib/admin/subscribers/StepDialog.svelte';
  import {
    berlinClock, berlinDateTime, duration, lastRun, plural, rewardMessage, runResult, stepLabel, untilText,
  } from '$lib/admin/subscriber-rewards';
  import Dialog from '$lib/components/Dialog.svelte';
  import Icon from '$lib/components/Icon.svelte';
  import Problem from '$lib/components/Problem.svelte';
  import { forgetCatalog, loadCatalog, type Catalog } from '$lib/cosmetics/store.svelte';
  import { clean, count } from '$lib/format';
  import type { SubscriberRewardFieldsFragment } from '$lib/gql/graphql';
  import { DELETE_SUBSCRIBER_REWARD, END_SUBSCRIBER_REWARD, PUSH_SUBSCRIBER_REWARD, RUN_SUBSCRIBER_REWARDS, SET_SUBSCRIBER_REWARD_ITEM_HIDDEN, SUBSCRIBER_REWARD_PREVIEW, SUBSCRIBER_REWARDS } from '$lib/queries';
  import { loader } from '$lib/tool/loader.svelte';
  import { notify } from '$lib/tool/notices.svelte';
  import { can } from '$lib/tool/session.svelte';

  type Reward = SubscriberRewardFieldsFragment;
  const canEdit = $derived(can('cosmetics.subscriber_rewards'));
  const canRun = $derived(can('cosmetics.subscriber_run'));

  const L = loader(async ({ fetch }) => (await gql(SUBSCRIBER_REWARDS, {}, fetch)).subscriberRewards);
  const board = $derived(L.data);
  const rewards = $derived(board?.rewards ?? []);
  const running = $derived(!!board?.openRun);
  // Ended steps are listed apart, in a folded section: they stay (and can be opened to give a new end).
  const active = $derived(rewards.filter((r) => r.state !== 'ENDED'));
  const finished = $derived(rewards.filter((r) => r.state === 'ENDED'));
  let finishedOpen = $state(false);

  // The clock for "in 3 h 12 min".
  let now = $state(Date.now());
  onMount(() => {
    const t = setInterval(() => (now = Date.now()), 30_000);
    return () => clearInterval(t);
  });

  // While a run is open the board is asked again every 2 s; the strip then shows the result, and a failure also gets a toast.
  let prevOpen: string | null = null;
  $effect(() => {
    const id = board?.openRun?.id ?? null;
    if (!id) return;
    const t = setInterval(() => void L.reload(), 2000);
    return () => clearInterval(t);
  });
  $effect(() => {
    const data = board;
    const id = data?.openRun?.id ?? null;
    untrack(() => {
      if (data && prevOpen && !id) {
        const done = data.runs.find((r) => r.id === prevOpen);
        if (done?.state === 'FAILED') notify(`The run failed. ${done.error ?? ''}`.trim(), true);
      }
      if (data) prevOpen = id;
    });
  });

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
    if (canEdit) untrack(() => void loadPicks());
  });

  // ?step=<id> scrolls to that card and marks it for a moment; so does a step just added or saved.
  let marked = $state<string | null>(null);
  let seen = '';
  function reveal(id: string) {
    const el = document.getElementById(`step-${id}`);
    if (!el) return;
    const calm = matchMedia('(prefers-reduced-motion: reduce)').matches;
    el.scrollIntoView({ block: 'center', behavior: calm ? 'auto' : 'smooth' });
    marked = id;
    setTimeout(() => (marked === id ? (marked = null) : null), 2400);
  }
  $effect(() => {
    const id = route.url.searchParams.get('step');
    if (!id || !board || seen === id) return;
    const found = board.rewards.some((r) => r.id === id);
    seen = id;
    if (found) {
      if (board.rewards.some((r) => r.id === id && r.state === 'ENDED')) finishedOpen = true;
      void tick().then(() => reveal(id));
    }
  });

  // ---- Add and edit ----
  let stepDialog: StepDialog;
  const edit = (r: Reward | null, preset?: number) => stepDialog.start(r, preset);
  // The page shows the result, so no toast: the card is brought into view and marked.
  async function saved(r: Reward) {
    await L.reload();
    await tick();
    reveal(r.id);
    // The button that opened the dialog may be gone (the empty board's): the new card takes the focus.
    const here = document.activeElement;
    if (!here || here === document.body || !here.isConnected) document.querySelector<HTMLElement>(`#step-${r.id} button`)?.focus();
  }

  // ---- Run now and Push now: asked first, in a dialog. They notify many people at once and say
  // how many in a sentence, which a Confirm bubble's one line can't hold. Remove uses the bubble. ----
  type Ask = { title: string; body: string; sure: string; counting?: boolean; go: () => Promise<void> };
  let ask = $state<Ask | null>(null);
  let asking: Dialog;
  let busy = $state(false);
  let token = 0;
  function confirm(a: Ask) {
    ask = a;
    asking.open();
  }
  async function answered(e: SubmitEvent) {
    e.preventDefault();
    if (!ask || busy || ask.counting) return;
    busy = true;
    try {
      await ask.go();
      asking.close();
    } catch (err) {
      asking.close();
      notify(rewardMessage(err), true);
    } finally {
      busy = false;
      void L.reload();
    }
  }
  const runNow = () => {
    if (running) return;
    confirm({
      title: 'Run now',
      body: board?.waiting
        ? `Give what is waiting to ${plural(board.waiting, 'subscriber', 'subscribers')} now and launch the scheduled steps that are due. They each get a notification.`
        : 'Nothing is waiting. This still launches the scheduled steps that are due.',
      sure: 'Run now',
      go: async () => void (await gql(RUN_SUBSCRIBER_REWARDS, {})),
    });
  };
  async function push(r: Reward) {
    const mine = ++token;
    const go = async () => void (await gql(PUSH_SUBSCRIBER_REWARD, { id: r.id }));
    const what = plural(r.items.length, 'cosmetic', 'cosmetics');
    const base = { title: `Push ${stepLabel(r.minMonths)}`, sure: 'Push now', go };
    if (r.state === 'LIVE') {
      confirm({ ...base, body: `Give ${what} to ${plural(r.waiting, 'subscriber', 'subscribers')} now. They each get a notification.` });
      return;
    }
    // Not launched yet: ask the API how many qualify, so the sentence has the number.
    confirm({ ...base, body: 'Counting who qualifies…', counting: true });
    let body = `Give ${what} to every subscriber who qualifies now. This also launches the step.`;
    try {
      const list = r.items.map((i) => ({ kind: i.kind, id: i.id }));
      const p = (await gql(SUBSCRIBER_REWARD_PREVIEW, { minMonths: r.minMonths, items: list })).subscriberRewardPreview;
      body = `Give ${plural(p.cosmetics, 'cosmetic', 'cosmetics')} to ${plural(p.accounts, 'subscriber', 'subscribers')} now. This also launches the step.`;
    } catch {
      /* the general sentence stays */
    }
    if (mine !== token || !ask) return;
    ask = { ...ask, body: `${body} They each get a notification.`, counting: false };
    // While counting the dialog had nothing to focus: Cancel, as in the other dialogs, is the way in.
    await tick();
    const here = document.activeElement;
    if (here instanceof HTMLDialogElement) [...here.querySelectorAll('button')].find((b) => b.textContent?.trim() === 'Cancel')?.focus();
  }
  // End now: a Confirm bubble on the card; the step moves to the Ended list when the board is read again.
  let ending = $state<string | null>(null);
  async function endNow(r: Reward) {
    ending = r.id;
    try {
      await gql(END_SUBSCRIBER_REWARD, { id: r.id });
      await L.reload();
      await tick();
      document.querySelector<HTMLElement>('.ladder button, .ladder a')?.focus();
    } catch (err) {
      notify(rewardMessage(err), true);
      void L.reload();
    } finally {
      ending = null;
    }
  }
  // The eye on an item chip: keeps the item out of "Monthly cosmetics" on the hub, or shows it again.
  // The reward still gives it. The board is read again, so the chip's marker follows the server.
  let hiding = $state<string | null>(null);
  async function hide(r: Reward, i: Reward['items'][number], hidden: boolean) {
    hiding = i.kind + i.id;
    try {
      await gql(SET_SUBSCRIBER_REWARD_ITEM_HIDDEN, { rewardId: r.id, kind: i.kind, cosmeticId: i.id, hidden });
      await L.reload();
    } catch (err) {
      notify(rewardMessage(err), true);
      void L.reload();
    } finally {
      hiding = null;
    }
  }
  // Remove is a Confirm bubble on the card. The card going is the result; focus moves to its neighbour.
  let removing = $state<string | null>(null);
  async function remove(r: Reward) {
    const at = rewards.findIndex((x) => x.id === r.id);
    const next = rewards[at + 1] ?? rewards[at - 1];
    removing = r.id;
    try {
      await gql(DELETE_SUBSCRIBER_REWARD, { id: r.id });
      await L.reload();
      await tick();
      const to = next ? document.querySelector<HTMLElement>(`#step-${next.id} button, #step-${next.id} a`) : document.querySelector<HTMLElement>('.first button');
      to?.focus();
    } catch (err) {
      notify(rewardMessage(err), true);
      void L.reload();
    } finally {
      removing = null;
    }
  }

  const last = $derived(board ? lastRun(board.runs) : null);
  const who = (r: NonNullable<typeof board>['runs'][number]) => (r.trigger === 'SCHEDULE' || r.trigger === 'LAUNCH' ? 'Automatic' : r.requestedBy ? clean(r.requestedBy.displayName) : 'Staff');
  const how = (r: NonNullable<typeof board>['runs'][number]) => (r.trigger === 'PUSH' ? 'Push' : r.trigger === 'LAUNCH' ? 'Launch' : r.trigger === 'MANUAL' ? 'Run now' : 'Schedule');
  const auditHref = '/admin/audit?action=' + encodeURIComponent('subscriber_rewards.run,subscriber_rewards.run_requested,subscriber_reward.created,subscriber_reward.updated,subscriber_reward.deleted,subscriber_reward.pushed,subscriber_reward.ended,subscriber_reward.item_hidden');
  const canAudit = $derived(can('audit.view'));
</script>

<svelte:head><title>Subscribers - Admin - cyex.tv</title></svelte:head>

<Bar title="Subscribers" count={board ? `${count(board.subscribers)} running` : null}>
  {#snippet actions()}
    {#if canEdit && board && rewards.length}<button class="ui-btn primary small" type="button" onclick={() => edit(null)}><Icon name="plus" size={15} />New step</button>{/if}
  {/snippet}
</Bar>

{#if board}
  <section class="strip" aria-label="Summary">
    <p class="fact" title="Europe/Berlin"><span class="k">Next run</span> <b class="ui-num">{berlinClock(board.nextRunAt)}</b>, in <span class="ui-num">{untilText(board.nextRunAt, now)}</span></p>
    <p class="fact">
      <span class="k">Last run</span>
      {#if last}<b class="ui-num" title="Europe/Berlin">{berlinDateTime(last.finishedAt ?? last.createdAt)}</b>, <span class:bad={last.state === 'FAILED'}>{runResult(last)}</span>{:else}<span class="dim">none yet</span>{/if}
    </p>
    {#if board.waiting}<p class="fact"><b class="ui-num wait">{count(board.waiting)}</b> waiting</p>{/if}
    <span class="gap"></span>
    {#if canRun}
      <button class="ui-btn primary small" type="button" aria-disabled={running} class:idle={running} onclick={runNow}>
        {#if running}<span class="ui-spinner sm" aria-hidden="true"></span>Running…{:else}<Icon name="play" size={14} />Run now{/if}
      </button>
    {/if}
  </section>

  {#if !rewards.length}
    <section class="first">
      <h2>No steps yet</h2>
      <ol>
        <li>Create the badge or paint with its own tool: <a href="/admin/cosmetics/badges">Badges</a> or <a href="/admin/cosmetics/paints">Paints</a>.</li>
        <li>Add a step here and pick it.</li>
        <li>Launch it now or at a time you set: subscribers get it right then.</li>
      </ol>
      {#if canEdit}<button class="ui-btn primary" type="button" onclick={() => edit(null)}><Icon name="plus" size={15} />New step</button>{/if}
    </section>
  {:else}
    {#if active.length}
      <ol class="ladder" aria-label="Steps">
        {#each active as r (r.id)}
          <li id="step-{r.id}" class="step" class:live={r.state === 'LIVE'}>
            <StepCard reward={r} {canEdit} {canRun} {running} {now} ending={ending === r.id} marked={marked === r.id} removing={removing === r.id} onedit={() => edit(r)} onpush={() => push(r)} onend={() => endNow(r)} {hiding} onhide={(i, h) => hide(r, i, h)} onremove={() => remove(r)} />
          </li>
        {/each}
      </ol>
    {:else}
      <p class="none">No running steps. Everything has ended; open one below to give it a new end, or add a step.</p>
    {/if}
    {#if finished.length}
      <details class="runs ended" bind:open={finishedOpen}>
        <summary><Icon name="chevron-right" size={14} />Ended <span class="ui-hint ui-num">{count(finished.length)}</span></summary>
        <ol class="ladder" aria-label="Ended steps">
          {#each finished as r (r.id)}
            <li id="step-{r.id}" class="step">
              <StepCard reward={r} {canEdit} {canRun} {running} {now} marked={marked === r.id} removing={removing === r.id} onedit={() => edit(r)} onpush={() => push(r)} onend={() => endNow(r)} {hiding} onhide={(i, h) => hide(r, i, h)} onremove={() => remove(r)} />
            </li>
          {/each}
        </ol>
      </details>
    {/if}
  {/if}

  <details class="runs">
    <summary><Icon name="chevron-right" size={14} />Runs <span class="ui-hint ui-num">last {count(board.runs.length)}</span></summary>
    {#if !board.runs.length}
      <p class="none">No runs yet. The first one is at the next run time.</p>
    {:else}
      <ul class="runlist">
        {#each board.runs as r (r.id)}
          <li class:failed={r.state === 'FAILED'}>
            <span class="when ui-num" title="Europe/Berlin">{berlinDateTime(r.createdAt)}</span>
            <span class="by">{who(r)}<span class="dim"> · {how(r)}</span></span>
            <span class="res">
              {#if r.state === 'FAILED'}<b class="bad">Failed</b>{:else if r.state !== 'DONE'}{r.state === 'QUEUED' ? 'Queued' : 'Running…'}{:else}<span class="ui-num">{plural(r.given, 'cosmetic', 'cosmetics')}</span> to <span class="ui-num">{plural(r.accounts, 'account', 'accounts')}</span>{/if}
              {#if duration(r.startedAt, r.finishedAt)}<span class="dim ui-num"> · {duration(r.startedAt, r.finishedAt)}</span>{/if}
            </span>
            {#if r.error}<span class="err">{r.error}</span>{/if}
          </li>
        {/each}
      </ul>
    {/if}
    {#if canAudit}<p class="more"><a href={auditHref}>Open these in the audit log</a></p>{/if}
  </details>
{:else if L.error}
  <Problem cause={L.cause ?? 'server'} home={{ href: '/admin', label: 'Back to admin' }} onretry={() => L.reload()} />
{:else}
  <div class="sk" role="status" aria-label="Loading subscribers">
    <div class="sk-strip"></div>
    <ol class="ladder">
      {#each Array(3) as _, i (i)}
        <li class="step"><div class="sk-card"><span class="a"></span><span class="b"></span><span class="c"></span></div></li>
      {/each}
    </ol>
  </div>
{/if}

<StepDialog bind:this={stepDialog} {rewards} {catalog} catalogFailed={catalogFailed} onsaved={saved} />

<Dialog bind:this={asking} title={ask?.title ?? ''} {busy} onsubmit={answered}>
  <p class="body-text" aria-live="polite">{ask?.body}</p>
  {#snippet footer()}
    <button class="ui-btn secondary" type="button" onclick={() => asking.close()}>Cancel</button>
    <button class="ui-btn primary" type="submit" disabled={busy || ask?.counting}>{busy ? 'Working…' : ask?.sure}</button>
  {/snippet}
</Dialog>

<style>
  .strip { display: flex; flex-wrap: wrap; align-items: center; gap: 4px 20px; min-height: 40px; padding: 4px 0 10px; margin-bottom: 12px; border-bottom: 1px solid var(--border); font-size: var(--t-small); }
  .fact { margin: 0; color: var(--muted); }
  .fact .k { color: var(--dim); }
  .fact b { color: var(--text); font-weight: 600; }
  .fact .wait { color: var(--accent-text); }
  .bad { color: var(--red); font-weight: 600; }
  .dim { color: var(--dim); }
  .gap { flex: 1 1 0; min-width: 0; }
  .ui-spinner.sm { width: 14px; height: 14px; }
  .ui-btn.idle { opacity: .5; cursor: not-allowed; }

  /* The ladder: a hairline rail on the left with a dot per step, tokens only. */
  .ladder { list-style: none; margin: 0; padding: 0; display: grid; gap: 8px; }
  .step { position: relative; padding-left: 22px; min-width: 0; scroll-margin: 80px; }
  .step::before { content: ''; position: absolute; left: 5px; top: -8px; bottom: -8px; width: 1px; background: var(--border-strong); }
  .step:first-child::before { top: 20px; }
  .step:last-child::before { bottom: auto; height: 28px; }
  .step:only-child::before { display: none; }
  .step::after { content: ''; position: absolute; left: 1px; top: 17px; width: 9px; height: 9px; box-sizing: border-box; border: 1px solid var(--border-strong); border-radius: 50%; background: var(--bg); }
  .step.live::after { background: var(--green); border-color: var(--green); }

  .first { display: grid; gap: 10px; justify-items: start; padding: 20px 0; max-width: 56ch; }
  .first h2 { margin: 0; font-size: var(--t-h3, 1.1rem); font-weight: 600; }
  .first ol { margin: 0; padding-left: 20px; display: grid; gap: 4px; color: var(--muted); font-size: var(--t-small); }

  .runs { margin-top: 20px; border-top: 1px solid var(--border); }
  .runs summary { display: flex; align-items: center; gap: 6px; min-height: 40px; cursor: pointer; font-size: var(--t-small); font-weight: 600; list-style: none; }
  .runs summary::-webkit-details-marker { display: none; }
  .runs summary :global(svg) { transition: rotate var(--fast, .15s); color: var(--muted); }
  .runs[open] summary :global(svg) { rotate: 90deg; }
  .runs summary:focus-visible { outline: 2px solid var(--focus-ring); outline-offset: 2px; }
  .ended .ladder { padding-bottom: 12px; }
  .none { margin: 0; padding: 8px 0 12px; font-size: var(--t-small); color: var(--muted); }
  .runlist { list-style: none; margin: 0; padding: 0; }
  .runlist li { display: flex; flex-wrap: wrap; align-items: baseline; gap: 2px 16px; padding: 8px 0; border-top: 1px solid var(--border); font-size: var(--t-small); }
  .runlist .when { flex: 0 0 9.5em; color: var(--muted); }
  .runlist .by { flex: 1 1 10em; min-width: 0; }
  .runlist .res { flex: 2 1 14em; min-width: 0; }
  .runlist .err { flex: 1 1 100%; color: var(--red); font-size: var(--t-fine); overflow-wrap: anywhere; }
  .more { margin: 0; padding: 8px 0; font-size: var(--t-small); }
  .body-text { margin: 0; font-size: var(--t-small); color: var(--muted); line-height: 1.5; }

  .sk { display: grid; gap: 12px; }
  .sk-strip { height: 40px; border-bottom: 1px solid var(--border); background: linear-gradient(var(--elevated-2), var(--elevated-2)) 0 0 / 60% 16px no-repeat; }
  .sk-card { display: grid; gap: 8px; min-height: 72px; padding: 12px; border: 1px solid var(--border); border-radius: var(--radius-card, var(--radius)); background: var(--surface); }
  .sk-card span { display: block; height: 14px; border-radius: var(--radius-sm); background: var(--elevated-2); }
  .sk-card .a { width: 30%; }
  .sk-card .b { width: 55%; }
  .sk-card .c { width: 20%; }
  @media (prefers-reduced-motion: reduce) { .runs summary :global(svg) { transition: none; } }
</style>
