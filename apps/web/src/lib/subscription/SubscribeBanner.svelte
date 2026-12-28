<script lang="ts">
  // The shop's feature for the subscription: the subscription's coin on a pool of light, the four benefits by name, and the way in (subscribe, or
  // your subscription when one runs) with gifting beside it. Subscribing and gifting themselves
  // happen on /me/subscription.
  import Icon from '$lib/components/Icon.svelte';
  import Mark from '$lib/components/Mark.svelte';
  import { onMount } from 'svelte';
  import { loadSlotRules, slotRules } from '$lib/sets/slots-live.svelte';
  import { benefits } from './benefits';
  import SubArt from './SubArt.svelte';

  /** Signed in, and whether a subscription (paid or gifted) runs now. */
  let { signedIn, subscribed = false }: { signedIn: boolean; subscribed?: boolean } = $props();

  onMount(() => void loadSlotRules());
  const to = (path: string) => (signedIn ? path : `/signin?back=${encodeURIComponent(path)}`);
</script>

<section class="banner" aria-labelledby="sub-banner-h">
  <div class="copy">
    <p class="kicker"><Mark size={18} lit="middle" />Subscription</p>
    <h2 id="sub-banner-h">{subscribed ? 'You’re subscribed' : 'Subscribe to cyex.tv'}</h2>
    <ul aria-label="What you get">
      {#each benefits(slotRules()) as b (b.key)}<li><Icon name={b.icon} size={18} /><b>{b.title}</b><span>{b.short}</span></li>{/each}
    </ul>
    <div class="acts">
      <a class="btn btn-s btn-primary" href={to('/me/subscription')}>{subscribed ? 'Your subscription' : 'Subscribe'}<span class="arrow"><Icon name="arrow-right" size={15} /></span></a>
      <a class="btn btn-s" href={to('/me/subscription?give')}><Icon name="gift" size={15} />Gift a subscription</a>
    </div>
  </div>
  <div class="stage" aria-hidden="true">
    <div class="piece coin"><SubArt kind="coin" /></div>
  </div>
</section>

<style>
  p, h2, ul { margin: 0; }
  .banner { display: grid; grid-template-columns: minmax(0, 1fr) minmax(240px, 420px); align-items: stretch; min-height: 268px; margin: 0 0 24px;
    border: 1px solid var(--border); border-radius: var(--radius-card); background: var(--surface); overflow: hidden; }
  .copy { display: grid; align-content: center; justify-items: start; gap: 8px; min-width: 0; padding: 28px 20px 28px 28px; }
  .kicker { display: flex; align-items: center; gap: 10px; margin-bottom: 4px; font-size: var(--t-ui); font-weight: 500; color: var(--muted); }
  h2 { font-size: var(--t-h3-sub); font-weight: 600; line-height: 1.1; letter-spacing: -.03em; text-wrap: balance; }
  /* Two aligned columns: icon, name, and a few words under it. */
  ul { list-style: none; padding: 0; display: grid; grid-template-columns: repeat(2, auto); gap: 14px clamp(20px, 2.5vw, 40px); margin-top: 12px; font-size: var(--t-small); line-height: 1.35; }
  li { display: grid; align-content: start; grid-template-columns: 18px minmax(0, 1fr); column-gap: 10px; min-width: 0; }
  li :global(svg) { grid-row: 1 / span 2; margin-top: 1px; color: var(--accent-text); }
  li b { font-weight: 600; }
  li span { color: var(--muted); font-size: var(--t-fine); }
  .acts { display: flex; flex-wrap: wrap; gap: 8px; margin-top: 18px; }
  .acts .btn:not(.btn-primary) :global(svg) { color: var(--muted); }
  @media (hover: hover) and (pointer: fine) { .acts .btn:hover .arrow { transform: translateX(3px); } }

  .stage { position: relative; min-height: 268px; border-left: 1px solid var(--border); overflow: hidden;
    background: var(--bg); }
  .piece { position: absolute; }
  .coin { left: 50%; top: 50%; width: 230px; height: 230px; translate: -50% -50%; }
  @media (max-width: 719.98px) {
    .banner { grid-template-columns: minmax(0, 1fr); }
    .copy { padding: 20px; }
    .stage { order: -1; min-height: 176px; border-left: 0; border-bottom: 1px solid var(--border); }
    .coin { width: 150px; height: 150px; }
  }
  @media (max-width: 479.98px) { ul { grid-template-columns: minmax(0, 1fr); gap: 10px; } }
</style>
