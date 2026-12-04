<script lang="ts">
  // The shop's feature for the subscription: the artwork's star, what it is in one line, the four
  // benefits by name, and the way in (subscribe, or your subscription when one runs) with gifting
  // beside it. Subscribing and gifting themselves happen on /me/subscription.
  import Icon from '$lib/components/Icon.svelte';
  import { BENEFITS } from './hub';
  import SubArt from './SubArt.svelte';

  /** Signed in, and whether a subscription (paid or gifted) runs now. */
  let { signedIn, subscribed = false }: { signedIn: boolean; subscribed?: boolean } = $props();

  const to = (path: string) => (signedIn ? path : `/signin?back=${encodeURIComponent(path)}`);
</script>

<section class="banner" aria-labelledby="sub-banner-h">
  <div class="copy">
    <p class="kicker">Subscription</p>
    <h2 id="sub-banner-h">{subscribed ? 'You’re subscribed' : 'Subscribe to cyex.tv'}</h2>
    <p class="line">More room for your emotes, a moving profile picture, and badges and namepaints that grow with your months.</p>
    <ul aria-label="What you get">
      {#each BENEFITS as b (b.key)}<li><Icon name={b.icon} size={15} />{b.title}</li>{/each}
    </ul>
    <div class="acts">
      <a class="btn btn-s btn-primary" href={to('/me/subscription')}>{subscribed ? 'Your subscription' : 'Subscribe'}</a>
      <a class="btn btn-s" href={to('/me/subscription?give')}><Icon name="gift" size={15} />Gift a subscription</a>
    </div>
  </div>
  <div class="star"><SubArt kind="star" icon="star" iconSize={56} /></div>
</section>

<style>
  p, h2, ul { margin: 0; }
  .banner { display: grid; grid-template-columns: minmax(0, 1fr) minmax(200px, 340px); align-items: center; gap: 24px; min-height: 236px; margin: 0 0 20px; padding-left: 28px;
    border: 1px solid var(--border); border-radius: var(--radius-card); background: var(--surface); overflow: hidden; }
  .copy { display: grid; justify-items: start; gap: 8px; min-width: 0; padding: 24px 0; }
  .kicker { font-size: var(--t-label, 11px); font-weight: 600; letter-spacing: .06em; text-transform: uppercase; color: var(--dim); }
  h2 { font-size: var(--t-h3-sub); font-weight: 600; line-height: 1.15; letter-spacing: -.02em; }
  .line { max-width: 56ch; font-size: var(--t-ui); line-height: 1.5; color: var(--muted); }
  ul { list-style: none; padding: 0; display: flex; flex-wrap: wrap; gap: 6px 18px; margin-top: 4px; font-size: var(--t-small); }
  li { display: inline-flex; align-items: center; gap: 6px; }
  li :global(svg) { flex: none; color: var(--dim); }
  .acts { display: flex; flex-wrap: wrap; gap: 8px; margin-top: 12px; }
  .acts .btn :global(svg) { color: var(--muted); }
  .star { align-self: stretch; min-height: 236px; background: var(--bg); border-left: 1px solid var(--border); }
  @media (max-width: 719.98px) {
    .banner { grid-template-columns: minmax(0, 1fr); gap: 0; padding: 0; }
    .copy { padding: 20px; }
    .star { order: -1; min-height: 160px; border-left: 0; border-bottom: 1px solid var(--border); }
  }
  /* A phone: the line says it; the list of names would make the banner taller than the screen's half. */
  @media (max-width: 639.98px) { ul { display: none; } }
</style>
