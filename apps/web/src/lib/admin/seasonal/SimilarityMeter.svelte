<script lang="ts">
  // How close the version's picture is to the family's (a dHash score, 0 to 100). Below 70, or
  // with no score, a second, different moderator has to approve: said in words, not only colour.
  import { SECOND_REVIEW_BELOW, scoreState } from './links';

  let { score, nearIdentical = false }: { score: number | null; nearIdentical?: boolean } = $props();
  const s = $derived(scoreState(score));
</script>

<section class="sim" class:low={s.low} aria-label="Image similarity">
  <div class="row">
    <span class="adm-label">Image similarity</span>
    <span class="score adm-num">{score === null ? '–' : `${score}%`}</span>
    <ul class="adm-flags"><li class={s.low ? 'warn' : 'ok'}>{s.label}</li>{#if s.low}<li class="warn">Needs two moderators</li>{/if}</ul>
  </div>
  {#if score !== null}
    <div class="track" role="meter" aria-valuemin={0} aria-valuemax={100} aria-valuenow={score} aria-label="{score}% similar">
      <span class="fill" style:width="{score}%"></span>
      <span class="thr" style:left="{SECOND_REVIEW_BELOW}%"></span>
    </div>
    <div class="scale" aria-hidden="true"><span class="lo">0</span><span style:left="{SECOND_REVIEW_BELOW}%">Second moderator below {SECOND_REVIEW_BELOW}%</span><span class="hi">100</span></div>
  {:else}
    <p class="ui-hint">No score: one of the pictures has no fingerprint to compare. Check by eye; two moderators decide.</p>
  {/if}
  {#if nearIdentical}<p class="near">Near-identical: probably a copy of the original, not a seasonal version.</p>{/if}
</section>

<style>
  .sim { display: grid; gap: 8px; padding: 12px 0; border-top: 1px solid var(--border); border-bottom: 1px solid var(--border); }
  .row { display: flex; flex-wrap: wrap; align-items: baseline; gap: 6px 12px; }
  .score { font-size: 22px; font-weight: 600; letter-spacing: -.02em; }
  .track { position: relative; height: 8px; border-radius: var(--radius-pill); background: var(--elevated-2); box-shadow: inset 0 0 0 1px var(--border); }
  .fill { position: absolute; inset: 0 auto 0 0; border-radius: var(--radius-pill); background: var(--green); transition: width var(--slow) var(--ease); }
  .low .fill { background: var(--red); }
  .thr { position: absolute; top: -4px; bottom: -4px; width: 2px; margin-left: -1px; border-radius: 1px; background: var(--text); }
  .scale { position: relative; height: 16px; font-size: var(--t-fine); color: var(--dim); }
  .scale span { position: absolute; translate: -50% 0; white-space: nowrap; }
  .scale .lo { left: 0; translate: 0 0; }
  .scale .hi { right: 0; translate: 0 0; }
  .ui-hint, .near { margin: 0; }
  .near { font-size: var(--t-small); color: var(--yellow); font-weight: 600; }
  @media (prefers-reduced-motion: reduce) { .fill { transition: none; } }
  @container (max-width: 420px) { .scale span:not(.lo):not(.hi) { display: none; } }
</style>
