<script lang="ts">
  // An uploader's standing (karma, ADR 0041). With `breakdown` (the owner's Overview, and staff on
  // someone's Overview) a short summary: the points, a slim bar towards instant approval (which
  // points from imports don't count towards), the streak, and a link to
  // the Upload standing tab, which has the chart, the rules and the changes. Without it (the staff
  // account page, `own` false, with Reset beside it for those who may) the figures in full: points,
  // streak and what the next approval adds, how far to instant approval, and what lowers it.
  import FactRows from '$lib/components/FactRows.svelte';
  import Icon from '$lib/components/Icon.svelte';
  import { count, date } from '$lib/format';
  import type { KarmaFieldsFragment } from '$lib/gql/graphql';
  import { importsAside, points, signed } from './karma-chart';
  import { loadStandingRules, standingRules } from '$lib/standing/live.svelte';
  import { lowers } from '$lib/standing/rules';
  import { onMount } from 'svelte';

  type Props = { karma: KarmaFieldsFragment; own?: boolean; breakdown?: string };
  let { karma, own = true, breakdown }: Props = $props();

  const pct = $derived(Math.round((Math.min(Math.max(karma.earnedPoints, 0), karma.threshold) / karma.threshold) * 100));
  const toGo = $derived(Math.max(0, karma.threshold - karma.earnedPoints));
  // What lowers it, in the live numbers (ADR 0070); today's until they load.
  const rules = $derived(standingRules());
  onMount(() => void loadStandingRules());
</script>

{#snippet bar()}
  <span class="track" role="meter" aria-label="Points toward instant approval" aria-valuemin={0} aria-valuemax={karma.threshold} aria-valuenow={Math.max(0, Math.min(karma.earnedPoints, karma.threshold))}><i style:width="{pct}%"></i></span>
{/snippet}

{#if breakdown}
  <div class="sum">
    <p class="big"><span class:warn={karma.points < 0}>{count(karma.points)}</span><span class="of">{karma.points === 1 ? ' point' : ' points'}</span></p>
    {@render bar()}
    <p class="ui-hint line">
      {#if karma.instantApproval}Instant approval is on.{:else}{points(toGo)} to instant approval.{importsAside(karma)}{/if}
      Streak {count(karma.streak)}, next approval {signed(karma.nextApprovalAdds)}.
    </p>
    <a class="more" href={breakdown}>View breakdown<Icon name="chevron-right" size={14} /></a>
  </div>
{:else}
  <FactRows label="Upload standing" items={[
    { label: 'Points', value: count(karma.points), tone: karma.points < 0 ? 'warn' : undefined },
    { label: 'Streak', value: `${count(karma.streak)}, next approval ${signed(karma.nextApprovalAdds)}` },
    { label: 'Instant approval', value: karma.instantApproval ? 'On' : 'Off', tone: karma.instantApproval ? 'ok' : 'muted' },
  ]} />

  <div class="goal">
    {@render bar()}
    <p class="ui-hint line">
      {#if karma.instantApproval}
        {own ? 'Your uploads are' : 'Their uploads are'} listed without waiting for review.
      {:else}
        {points(toGo)} to go. At {count(karma.threshold)}, new uploads are listed without waiting for review.{importsAside(karma)}
      {/if}
    </p>
    <p class="ui-hint line">{#if karma.paused}Paused: instant approval granted by staff.{:else}Lowered by: {lowers(rules)}{karma.nextDecayAt ? ` (next on ${date(karma.nextDecayAt)})` : ''}.{/if}</p>
  </div>
{/if}

<style>
  .goal { display: grid; gap: 6px; padding: 12px 0 14px; }
  .sum { display: grid; gap: 8px; padding: 12px 0 14px; justify-items: start; }
  .sum .track { width: 100%; }
  .big { margin: 0; font-size: 22px; font-weight: 600; line-height: 1; font-variant-numeric: tabular-nums; }
  .of { font-size: var(--t-small); font-weight: 500; color: var(--muted); }
  .warn { color: var(--yellow); }
  .track { display: block; height: 4px; border-radius: var(--radius-sm); background: var(--border); overflow: hidden; }
  .track i { display: block; height: 100%; border-radius: inherit; background: var(--primary); transition: width var(--base, .2s) var(--ease); }
  .line { margin: 0; }
  .more { display: inline-flex; align-items: center; gap: 2px; min-height: 32px; margin-left: -2px; padding: 0 2px; border-radius: var(--radius);
    font-size: var(--t-fine); font-weight: 500; color: var(--muted); }
  @media (hover: hover) { .more:hover { color: var(--text); } }
  @media (forced-colors: active) { .track i { background: Highlight; } }
  @media (prefers-reduced-motion: reduce) { :global(html:not([data-motion='full'])) .track i { transition: none; } }
</style>
