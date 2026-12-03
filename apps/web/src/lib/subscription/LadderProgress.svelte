<script lang="ts">
  // The month ladder: each step with its months (0 is "Every subscriber"), the ones you have
  // reached ticked, and a bar of how far it is to the next one. Text and a tick carry the state,
  // never colour alone.
  import Icon from '$lib/components/Icon.svelte';
  import Meter from '$lib/components/Meter.svelte';
  import { count } from '$lib/format';
  import type { HubProgress } from '$lib/queries';
  import { ladder } from './hub';

  let { progress }: { progress: Pick<HubProgress, 'months' | 'steps' | 'nextStep' | 'totalDays'> } = $props();
  const rungs = $derived(ladder(progress));
  const before = $derived(Math.max(0, ...progress.steps.filter((s) => s <= progress.months)));
  const span = $derived(progress.nextStep == null ? 0 : progress.nextStep - before);
  // Whole months plus the part month from the days counted so far.
  const done = $derived(Math.min(span, Math.max(0, progress.months - before) + Math.min(0.99, (progress.totalDays % 30) / 30)));
  const left = $derived(progress.nextStep == null ? 0 : progress.nextStep - progress.months);
</script>

{#if rungs.length}
  <div class="ladder">
    {#if progress.nextStep != null}
      <p class="to">
        <span>Next step at {progress.nextStep === 1 ? '1 month' : `${count(progress.nextStep)} months`}: {count(left)} {left === 1 ? 'month' : 'months'} to go</span>
        <span class="n ui-num">{count(progress.months)} of {count(progress.nextStep)}</span>
      </p>
      <Meter used={done} capacity={span} label="Progress to the next step" />
    {:else}
      <p class="to">You have reached every step.</p>
    {/if}
    <ol class="rungs">
      {#each rungs as r (r.months)}
        <li class:reached={r.reached} class:next={r.next}>
          <span class="mk" aria-hidden="true">{#if r.reached}<Icon name="check" size={13} stroke={2.4} />{/if}</span>
          <span class="lb">{r.label}</span>
          <span class="st">{r.reached ? 'Reached' : r.next ? 'Next' : ''}</span>
        </li>
      {/each}
    </ol>
  </div>
{/if}

<style>
  .ladder { display: grid; gap: 8px; }
  .to { margin: 0; display: flex; justify-content: space-between; gap: 12px; flex-wrap: wrap; font-size: var(--t-small); color: var(--muted); }
  .n { color: var(--dim); }
  .rungs { list-style: none; margin: 4px 0 0; padding: 0; display: grid; }
  li { display: flex; align-items: center; gap: 10px; min-height: 36px; border-top: 1px solid var(--border); font-size: var(--t-small); color: var(--muted); }
  .mk { flex: none; display: inline-grid; place-items: center; width: 16px; height: 16px; color: var(--accent-text); }
  li:not(.reached) .mk { border: 1px solid var(--border-strong); border-radius: 50%; }
  .lb { flex: 1; min-width: 0; }
  .reached { color: var(--text); }
  .next { color: var(--text); font-weight: 600; }
  .st { font-size: var(--t-fine); color: var(--dim); }
  .reached .st { color: var(--muted); }
</style>
