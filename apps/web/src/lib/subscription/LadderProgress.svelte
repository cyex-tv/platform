<script lang="ts">
  // The month ladder, two steps only: the one you have (ticked, "You have") with what it gives you
  // now, and the one you are working towards ("Next") with what it will give, and between them the
  // bar and how many days are left (counted from the time a running period adds; the step's date in
  // your own time zone). Once the time is there, the cosmetics come with the next twice-daily run:
  // then the ladder says when that is, in your local time. Wide, the three sit side by side (have,
  // bar, next); narrow, they stack. Text and a tick carry the state, never colour alone.
  import Icon from '$lib/components/Icon.svelte';
  import LocalTime from '$lib/components/LocalTime.svelte';
  import Meter from '$lib/components/Meter.svelte';
  import HubCosmetic from './HubCosmetic.svelte';
  import { count } from '$lib/format';
  import type { HubProgress } from '$lib/queries';
  import { ladder, stepTime, type LadderRow } from './hub';

  type Progress = Pick<
    HubProgress,
    'subscribed' | 'months' | 'steps' | 'nextStep' | 'totalDays' | 'reachedStep' | 'reachedCosmetics' | 'nextCosmetics' | 'nextStepAt' | 'reachedPending' | 'nextRunAt'
  >;
  let { progress }: { progress: Progress } = $props();
  const rows = $derived(ladder(progress));
  const way = $derived(stepTime(progress));
  // The reached step's cosmetics aren't all given yet: the next run brings them.
  const pending = $derived(progress.reachedPending > 0);
</script>

{#snippet row(r: LadderRow)}
  <section class="rung" class:reached={r.reached} class:next={!r.reached} aria-label="{r.reached ? 'You have' : 'Next'}: {r.label}">
    <p class="hd">
      <span class="mk" aria-hidden="true">{#if r.reached}<Icon name="check" size={13} stroke={2.4} />{/if}</span>
      <span class="lb">{r.label}</span>
      <span class="st">{#if r.reached && pending}Arrives <LocalTime iso={progress.nextRunAt} />{:else}{r.reached ? 'You have' : 'Next'}{/if}</span>
    </p>
    {#if r.cosmetics.length}
      <ul class="cos">
        {#each r.cosmetics as c (`${c.kind}:${c.id}`)}
          <li><HubCosmetic {c} size={20} /></li>
        {/each}
      </ul>
    {:else}
      <p class="none">No cosmetics at this step.</p>
    {/if}
  </section>
{/snippet}

<div class="fit"><div class="ladder" class:done={!rows.next}>
  {@render row(rows.have)}
  {#if rows.next && way}
    <div class="bar">
      <p class="to">
        {#if way.due}
          <span>Reached. Arrives with the next run</span>
          <span class="n ui-num"><LocalTime iso={progress.nextRunAt} /></span>
        {:else}
          <span>{count(way.left)} {way.left === 1 ? 'day' : 'days'} to go</span>
          {#if progress.nextStepAt}
            <span class="n ui-num">on <LocalTime iso={progress.nextStepAt} withTime={false} /></span>
          {:else}
            <span class="n">Counts while you’re subscribed</span>
          {/if}
        {/if}
      </p>
      <Meter used={way.done} capacity={way.span} label="Progress to the next step" />
    </div>
    {@render row(rows.next)}
  {:else}
    <p class="to all">You have reached every step.</p>
  {/if}
</div></div>

<style>
  /* The wrapper is the container: a container query sizes what is inside it, never itself. */
  .fit { container-type: inline-size; }
  .ladder { display: grid; gap: 8px; }
  .to { margin: 0; display: flex; justify-content: space-between; gap: 12px; flex-wrap: wrap; font-size: var(--t-small); color: var(--muted); }
  .n { color: var(--dim); }
  .bar { display: grid; gap: 8px; }
  .rung { display: grid; align-content: start; gap: 4px; padding-top: 8px; border-top: 1px solid var(--border); color: var(--muted); }
  .hd { margin: 0; display: flex; align-items: center; gap: 10px; min-height: 28px; font-size: var(--t-small); }
  .mk { flex: none; display: inline-grid; place-items: center; width: 16px; height: 16px; color: var(--accent-text); }
  .next .mk { border: 1px solid var(--border-strong); border-radius: 50%; }
  .lb { flex: 1; min-width: 0; color: var(--text); font-weight: 600; }
  .st { font-size: var(--t-fine); color: var(--dim); }
  .reached .st { color: var(--muted); }
  .cos { list-style: none; margin: 0; padding: 0 0 0 26px; display: grid; }
  .cos li { display: flex; align-items: center; gap: 8px; min-height: 30px; font-size: var(--t-small); color: var(--text); }
  .none { margin: 0; padding: 0 0 6px 26px; font-size: var(--t-small); color: var(--dim); }

  /* Wide: have | bar | next in one row, the bar centred between the two steps' headings. */
  @container (min-width: 640px) {
    .ladder { grid-template-columns: minmax(0, 1fr) minmax(0, 1.1fr) minmax(0, 1fr); gap: 0 24px; align-items: start; padding-top: 8px; border-top: 1px solid var(--border); }
    .ladder.done { grid-template-columns: minmax(0, 1fr) minmax(0, 2.1fr); }
    .rung { padding-top: 0; border-top: 0; }
    .bar { padding-top: 4px; }
    .all { align-self: center; }
  }
</style>
