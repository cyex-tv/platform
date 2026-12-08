<script lang="ts">
  // The month ladder, two steps only: the one you have (ticked, "You have") with what it gives you
  // now, and the one you are working towards ("Next") with what it will give, and between them the
  // bar and how many months are left. Wide, the three sit side by side (have, bar, next); narrow,
  // they stack. Text and a tick carry the state, never colour alone.
  import Icon from '$lib/components/Icon.svelte';
  import Meter from '$lib/components/Meter.svelte';
  import HubCosmetic from './HubCosmetic.svelte';
  import { count } from '$lib/format';
  import type { HubProgress } from '$lib/queries';
  import { ladder, type LadderRow } from './hub';

  type Progress = Pick<HubProgress, 'months' | 'steps' | 'nextStep' | 'totalDays' | 'reachedStep' | 'reachedCosmetics' | 'nextCosmetics'>;
  let { progress }: { progress: Progress } = $props();
  const rows = $derived(ladder(progress));
  const before = $derived(Math.max(0, ...progress.steps.filter((s) => s <= progress.months)));
  const span = $derived(progress.nextStep == null ? 0 : progress.nextStep - before);
  // Whole months plus the part month from the days counted so far.
  const done = $derived(Math.min(span, Math.max(0, progress.months - before) + Math.min(0.99, (progress.totalDays % 30) / 30)));
  const left = $derived(progress.nextStep == null ? 0 : progress.nextStep - progress.months);
</script>

{#snippet row(r: LadderRow)}
  <section class="rung" class:reached={r.reached} class:next={!r.reached} aria-label="{r.reached ? 'You have' : 'Next'}: {r.label}">
    <p class="hd">
      <span class="mk" aria-hidden="true">{#if r.reached}<Icon name="check" size={13} stroke={2.4} />{/if}</span>
      <span class="lb">{r.label}</span>
      <span class="st">{r.reached ? 'You have' : 'Next'}</span>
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
  {#if rows.next}
    <div class="bar">
      <p class="to">
        <span>{count(left)} {left === 1 ? 'month' : 'months'} to go</span>
        <span class="n ui-num">{count(progress.months)} of {count(rows.next.months)}</span>
      </p>
      <Meter used={done} capacity={span} label="Progress to the next step" />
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
