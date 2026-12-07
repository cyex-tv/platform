<script lang="ts">
  // What a subscription gives, as four feature cards in two rows: each with its piece of the 3D
  // artwork on a lit stage, a title, one line, and a link to where the benefit is used. The emotes
  // card shows your emote slots on a meter from what everyone has to the most (ADR 0057), so the
  // growth reads at a glance. Cards settle in once as they scroll into view (not under reduced motion).
    import Icon from '$lib/components/Icon.svelte';
  import Mark from '$lib/components/Mark.svelte';
  import { count } from '$lib/format';
  import { reveal } from '$lib/home/reveal';
  import { sectionHref } from '$lib/profile/rows';
  import { SLOTS_BASE, SLOTS_MAX, SLOTS_STEP } from '$lib/sets/capacity';
  import { BENEFITS, type Benefit } from './benefits';
  import SubArt from './SubArt.svelte';

  /** Your account's id (for the links to your cosmetics) and your emote slots; null signed out. */
  let { meId = null, slots = null }: { meId?: string | null; slots?: { unlocked: number } | null } = $props();

  const cosmetics = $derived(meId ? sectionHref(meId, 'cosmetics') : '/me/cosmetics');
  const href = (b: Benefit) => (b.key === 'emotes' ? '/me/sets' : b.key === 'picture' ? '/me/settings/picture' : cosmetics);
  const go = (b: Benefit) => (b.key === 'emotes' ? 'Your sets' : b.key === 'picture' ? 'Profile picture' : 'Your cosmetics');
  const unlocked = $derived(Math.min(SLOTS_MAX, Math.max(SLOTS_BASE, slots?.unlocked ?? SLOTS_BASE)));
  const fill = $derived((unlocked - SLOTS_BASE) / (SLOTS_MAX - SLOTS_BASE));
</script>

<section class="benefits" aria-labelledby="benefits-h">
  <h2 class="eyebrow" id="benefits-h"><Mark size={18} lit="middle" />What you get</h2>
  <ul>
    {#each BENEFITS as b, i (b.key)}
      <li use:reveal style:--i={i}>
        <a class="box" href={href(b)}>
          <span class="stage"><SubArt kind={b.key} icon={b.icon} iconSize={34} /></span>
          <span class="text">
            <span class="t">{b.title}</span>
            <span class="d">{b.text}</span>
            {#if b.key === 'emotes'}
              <span class="meter" aria-hidden="true">
                <span class="track"><span class="fill" style:--f={fill}></span></span>
                <span class="ends"><span>{count(SLOTS_BASE)}</span><span>+{count(SLOTS_STEP)} a month</span><span>{count(SLOTS_MAX)}</span></span>
              </span>
              <span class="sr-only">{slots ? `You have ${count(unlocked)} emote slots for your channel.` : ''}</span>
            {/if}
            <span class="go">{go(b)}<Icon name="chevron-right" size={14} /></span>
          </span>
        </a>
      </li>
    {/each}
  </ul>
</section>

<style>
  .benefits { margin-top: 64px; }
  /* The section's eyebrow (cyex-web): the mark with its middle bar lit, beside the name. */
  .eyebrow { display: flex; align-items: center; gap: 10px; margin: 0 0 18px; font-size: var(--t-ui); font-weight: 500; color: var(--muted); }
  ul { list-style: none; margin: 0; padding: 0; display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 16px; }
  li { display: grid; min-width: 0; }
  .box { display: grid; grid-template-columns: minmax(0, .9fr) minmax(0, 1.1fr); min-width: 0; min-height: 232px; border: 1px solid var(--border); border-radius: var(--radius-card);
    background: var(--surface); color: var(--text); text-decoration: none; overflow: hidden; transition: border-color var(--dur-hover), background-color var(--dur-hover); }
  /* The stage: the piece on the page's ground, under a soft pool of the accent's light. */
  .stage { position: relative; display: block; min-height: 200px; border-right: 1px solid var(--border);
    background: radial-gradient(60% 55% at 50% 52%, var(--accent-wash), transparent 70%), var(--bg); }
  .stage::after { content: ''; position: absolute; left: 18%; right: 18%; bottom: 14%; height: 1px; background: linear-gradient(90deg, transparent, var(--border-strong), transparent); }
  .text { display: grid; align-content: center; gap: 6px; padding: 24px 24px 22px; }
  .t { font-size: var(--t-h3); font-weight: 600; letter-spacing: -.015em; line-height: 1.3; text-wrap: balance; }
  .d { font-size: var(--t-small); line-height: 1.55; color: var(--muted); text-wrap: pretty; }
  .go { display: inline-flex; align-items: center; gap: 2px; margin-top: 8px; font-size: var(--t-small); font-weight: 600; color: var(--accent-text); }
  .go :global(svg) { transition: transform var(--dur-move) var(--ease); }

  .meter { display: grid; gap: 6px; margin-top: 8px; }
  .track { position: relative; display: block; height: 6px; border-radius: 3px; background: var(--surface-2); box-shadow: inset 0 0 0 1px var(--border); overflow: hidden; }
  /* At least a sliver, so the start of the meter is never an empty track. */
  .fill { position: absolute; inset: 0 auto 0 0; width: max(6px, calc(var(--f) * 100%)); border-radius: inherit; background: var(--accent); box-shadow: 0 0 12px var(--accent-glow); }
  .ends { display: flex; justify-content: space-between; gap: 8px; font-size: var(--t-fine); color: var(--dim); font-variant-numeric: tabular-nums; }

  .box:active { transform: scale(.99); }
  @media (hover: hover) and (pointer: fine) {
    .box:hover { border-color: var(--border-strong); background: var(--surface-hover); }
    .box:hover .go :global(svg) { transform: translateX(3px); }
  }
  li:global([data-reveal]) { transition: opacity var(--dur-reveal) var(--ease), translate var(--dur-reveal) var(--ease); transition-delay: calc(var(--i) * var(--stagger)); }
  li:global([data-reveal='wait']) { opacity: 0; translate: 0 28px; }

  @media (max-width: 1099.98px) { .box { grid-template-columns: minmax(0, 1fr); } .stage { min-height: 180px; border-right: 0; border-bottom: 1px solid var(--border); } }
  @media (max-width: 719.98px) {
    ul { grid-template-columns: minmax(0, 1fr); gap: 12px; }
    .box { grid-template-columns: 112px minmax(0, 1fr); min-height: 0; }
    .stage { min-height: 112px; border-bottom: 0; border-right: 1px solid var(--border); }
    .text { padding: 16px; }
    .t { font-size: var(--t-ui); }
  }
</style>
