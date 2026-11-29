<script lang="ts">
  // An uploader's standing (karma, ADR 0041): points, streak and what the next approval adds, how
  // far to instant approval with a bar, and one line on what lowers it. On the owner's Overview
  // (only they see it) and on the staff account page (`own` false, with Reset for those who may).
  import FactRows from '$lib/components/FactRows.svelte';
  import { count, date } from '$lib/format';
  import type { KarmaFieldsFragment } from '$lib/gql/graphql';

  type Props = { karma: KarmaFieldsFragment; own?: boolean };
  let { karma, own = true }: Props = $props();

  const pct = $derived(Math.round((Math.min(Math.max(karma.points, 0), karma.threshold) / karma.threshold) * 100));
  const toGo = $derived(Math.max(0, karma.threshold - karma.points));
  const signed = (n: number) => (n > 0 ? `+${count(n)}` : count(n));
</script>

<FactRows label="Upload standing" items={[
  { label: 'Points', value: count(karma.points), mono: true, tone: karma.points < 0 ? 'warn' : undefined },
  { label: 'Streak', value: `${count(karma.streak)}, next approval ${signed(karma.nextApprovalAdds)}`, mono: true },
  { label: 'Instant approval', value: karma.instantApproval ? 'On' : 'Off', tone: karma.instantApproval ? 'ok' : 'muted' },
]} />

<div class="goal">
  <span class="track" role="meter" aria-label="Points toward instant approval" aria-valuemin={0} aria-valuemax={karma.threshold} aria-valuenow={Math.max(0, Math.min(karma.points, karma.threshold))}><i style:width="{pct}%"></i></span>
  <p class="ui-hint line">
    {#if karma.instantApproval}
      {own ? 'Your uploads are' : 'Their uploads are'} listed without waiting for review.
    {:else}
      {count(toGo)} {toGo === 1 ? 'point' : 'points'} to go. At {count(karma.threshold)}, new uploads are listed without waiting for review.
    {/if}
  </p>
  <p class="ui-hint line">Lowered by: unlisted -4, removed -10, and -10 for every 30 days without an approved upload{karma.nextDecayAt ? ` (next on ${date(karma.nextDecayAt)})` : ''}.</p>
</div>

<style>
  .goal { display: grid; gap: 6px; padding: 12px 0 14px; }
  .track { display: block; height: 4px; border-radius: var(--radius-sm); background: var(--border); overflow: hidden; }
  .track i { display: block; height: 100%; border-radius: inherit; background: var(--primary); transition: width var(--base, .2s) var(--ease); }
  .line { margin: 0; }
  @media (forced-colors: active) { .track i { background: Highlight; } }
  @media (prefers-reduced-motion: reduce) { :global(html:not([data-motion='full'])) .track i { transition: none; } }
</style>
