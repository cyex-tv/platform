<script lang="ts">
  // The month ladder, two rows only: the step you have (ticked, "Reached") and the one you are
  // working towards ("Next"), each with its cosmetics, and between them the bar and how many
  // months are left. Text and a tick carry the state, never colour alone.
  import Icon from '$lib/components/Icon.svelte';
  import Meter from '$lib/components/Meter.svelte';
  import BadgeIcon from '$lib/cosmetics/BadgeIcon.svelte';
  import PaintedName from '$lib/cosmetics/PaintedName.svelte';
  import { clean, count } from '$lib/format';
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
  <section class="rung" class:reached={r.reached} class:next={!r.reached} aria-label={r.label}>
    <p class="hd">
      <span class="mk" aria-hidden="true">{#if r.reached}<Icon name="check" size={13} stroke={2.4} />{/if}</span>
      <span class="lb">{r.label}</span>
      <span class="st">{r.reached ? 'Reached' : 'Next'}</span>
    </p>
    {#if r.cosmetics.length}
      <ul class="cos">
        {#each r.cosmetics as c (`${c.kind}:${c.id}`)}
          <li>
            {#if c.kind === 'BADGE' && c.badge}
              <BadgeIcon badge={c.badge} size={20} /><span class="nm"><bdi>{clean(c.name)}</bdi></span>
            {:else if c.paint}
              <span class="sw" aria-hidden="true"><Icon name="brush" size={14} /></span><span class="nm"><PaintedName name={c.name} paint={c.paint} /></span>
            {:else}
              <span class="nm"><bdi>{clean(c.name)}</bdi></span>
            {/if}
            <span class="kind">{c.kind === 'BADGE' ? 'Badge' : 'Paint'}</span>
          </li>
        {/each}
      </ul>
    {/if}
  </section>
{/snippet}

<div class="ladder">
  {@render row(rows.have)}
  {#if rows.next}
    <p class="to">
      <span>{count(left)} {left === 1 ? 'month' : 'months'} to go</span>
      <span class="n ui-num">{count(progress.months)} of {count(rows.next.months)}</span>
    </p>
    <Meter used={done} capacity={span} label="Progress to the next step" />
    {@render row(rows.next)}
  {:else}
    <p class="to">You have reached every step.</p>
  {/if}
</div>

<style>
  .ladder { display: grid; gap: 8px; }
  .to { margin: 0; display: flex; justify-content: space-between; gap: 12px; flex-wrap: wrap; font-size: var(--t-small); color: var(--muted); }
  .n { color: var(--dim); }
  .rung { display: grid; gap: 4px; padding-top: 8px; border-top: 1px solid var(--border); color: var(--muted); }
  .hd { margin: 0; display: flex; align-items: center; gap: 10px; min-height: 28px; font-size: var(--t-small); }
  .mk { flex: none; display: inline-grid; place-items: center; width: 16px; height: 16px; color: var(--accent-text); }
  .next .mk { border: 1px solid var(--border-strong); border-radius: 50%; }
  .lb { flex: 1; min-width: 0; color: var(--text); }
  .next .lb { font-weight: 600; }
  .st { font-size: var(--t-fine); color: var(--dim); }
  .reached .st { color: var(--muted); }
  .cos { list-style: none; margin: 0; padding: 0 0 0 26px; display: grid; }
  .cos li { display: flex; align-items: center; gap: 8px; min-height: 30px; font-size: var(--t-small); color: var(--text); }
  .sw { flex: none; display: inline-grid; place-items: center; width: 20px; height: 20px; color: var(--muted); }
  .nm { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-weight: 600; }
  .kind { flex: none; font-size: var(--t-fine); color: var(--muted); }
</style>
