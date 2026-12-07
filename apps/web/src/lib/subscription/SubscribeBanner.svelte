<script lang="ts">
  // The shop's feature for the subscription: the subscription's coin with a gift box beside it on a
  // pool of light, what it is in one line, the four benefits by name, and the way in (subscribe, or
  // your subscription when one runs) with gifting beside it. Subscribing and gifting themselves
  // happen on /me/subscription.
  import Icon from '$lib/components/Icon.svelte';
  import Mark from '$lib/components/Mark.svelte';
  import { BENEFITS } from './benefits';
  import SubArt from './SubArt.svelte';

  /** Signed in, and whether a subscription (paid or gifted) runs now. */
  let { signedIn, subscribed = false }: { signedIn: boolean; subscribed?: boolean } = $props();

  const to = (path: string) => (signedIn ? path : `/signin?back=${encodeURIComponent(path)}`);
</script>

<section class="banner" aria-labelledby="sub-banner-h">
  <div class="copy">
    <p class="kicker"><Mark size={18} lit="middle" />Subscription</p>
    <h2 id="sub-banner-h">{subscribed ? 'You’re subscribed' : 'Subscribe to cyex.tv'}</h2>
    <p class="line">More room for your emotes, a moving profile picture, and badges and namepaints that grow with your months.</p>
    <ul aria-label="What you get">
      {#each BENEFITS as b (b.key)}<li><Icon name={b.icon} size={15} />{b.title}</li>{/each}
    </ul>
    <div class="acts">
      <a class="btn btn-s btn-primary" href={to('/me/subscription')}>{subscribed ? 'Your subscription' : 'Subscribe'}<span class="arrow"><Icon name="arrow-right" size={15} /></span></a>
      <a class="btn btn-s" href={to('/me/subscription?give')}><Icon name="gift" size={15} />Gift a subscription</a>
    </div>
  </div>
  <div class="stage" aria-hidden="true">
    <span class="ring"></span>
    <div class="piece coin"><SubArt kind="coin" icon="star" iconSize={44} /></div>
    <div class="piece gift"><SubArt kind="gift" icon="gift" iconSize={22} /></div>
  </div>
</section>

<style>
  p, h2, ul { margin: 0; }
  .banner { display: grid; grid-template-columns: minmax(0, 1fr) minmax(240px, 420px); align-items: stretch; min-height: 268px; margin: 0 0 24px;
    border: 1px solid var(--border); border-radius: var(--radius-card); background: var(--surface); overflow: hidden; }
  .copy { display: grid; align-content: center; justify-items: start; gap: 8px; min-width: 0; padding: 28px 0 28px 28px; }
  .kicker { display: flex; align-items: center; gap: 10px; margin-bottom: 4px; font-size: var(--t-ui); font-weight: 500; color: var(--muted); }
  h2 { font-size: var(--t-h3-sub); font-weight: 600; line-height: 1.1; letter-spacing: -.03em; text-wrap: balance; }
  .line { max-width: 56ch; font-size: var(--t-ui); line-height: 1.55; color: var(--muted); text-wrap: pretty; }
  ul { list-style: none; padding: 0; display: flex; flex-wrap: wrap; gap: 6px; margin-top: 6px; font-size: var(--t-small); }
  li { display: inline-flex; align-items: center; gap: 6px; height: 30px; padding: 0 10px; border: 1px solid var(--border); border-radius: var(--radius-btn); background: var(--bg); }
  li :global(svg) { flex: none; color: var(--accent-text); }
  .acts { display: flex; flex-wrap: wrap; gap: 8px; margin-top: 12px; }
  .acts .btn:not(.btn-primary) :global(svg) { color: var(--muted); }
  @media (hover: hover) and (pointer: fine) { .acts .btn:hover .arrow { transform: translateX(3px); } }

  .stage { position: relative; min-height: 268px; border-left: 1px solid var(--border); overflow: hidden;
    background: radial-gradient(50% 50% at 50% 50%, var(--accent-wash), transparent 72%), var(--bg); }
  .ring { position: absolute; left: 50%; top: 50%; width: 250px; height: 250px; border: 1px dashed var(--border); border-radius: 50%; translate: -50% -50%; }
  .piece { position: absolute; }
  .coin { left: 50%; top: 50%; width: 230px; height: 230px; translate: -54% -50%; }
  .gift { right: 6%; bottom: 8%; width: 112px; height: 112px; }
  @media (max-width: 719.98px) {
    .banner { grid-template-columns: minmax(0, 1fr); }
    .copy { padding: 20px; }
    .stage { order: -1; min-height: 176px; border-left: 0; border-bottom: 1px solid var(--border); }
    .coin { width: 150px; height: 150px; }
    .ring { width: 170px; height: 170px; }
    .gift { width: 76px; height: 76px; right: 12%; }
  }
  /* A phone: the line says it; the list of names would make the banner taller than the screen's half. */
  @media (max-width: 639.98px) { ul { display: none; } }
</style>
