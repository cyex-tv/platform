<script lang="ts">
  // Your subscription, on a page of its own (no account rail: nothing here but the subscription).
  // A head that says where it stands in one line (renews in, ends in, or the invitation) beside the
  // artwork's coin (the emblem, with a badge and a paint floating round it at other depths, on a pool
  // of light), and a chat line with your name as it shows with this month's cosmetics; under it the plan and what you can do with it, the month ladder, this month's
  // cosmetics and your gifts (lib/subscription/SubscriptionHub); then what a subscription gives, one
  // feature box each. This page loads the data, handles coming back from Polar's hosted page
  // (?checkout= for a subscription, ?gift= for a gift, ?campaign= for a campaign's free trial, ADR
  // 0056) and opens the gift dialog for ?give. A campaign offer the account can claim shows first.
  import { untrack } from 'svelte';
  import { loadOffers, stopWatching, watchClaim } from '$lib/campaigns/campaigns.svelte';
  import { page } from '$app/state';
  import Icon from '$lib/components/Icon.svelte';
  import Mark from '$lib/components/Mark.svelte';
  import PaintedName from '$lib/cosmetics/PaintedName.svelte';
  import { clean } from '$lib/format';
  import Problem from '$lib/components/Problem.svelte';
  import State from '$lib/components/State.svelte';
  import { loadHub, resetSubscription, subscription as sub, watchCheckout } from '$lib/shop/subscription.svelte';
  import Benefits from '$lib/subscription/Benefits.svelte';
  import { headline, hubOf } from '$lib/subscription/hub';
  import GiftDialog from '$lib/subscription/GiftDialog.svelte';
  import SubArt from '$lib/subscription/SubArt.svelte';
  import SubscriptionHub from '$lib/subscription/SubscriptionHub.svelte';
  import { resetGift, watchGift } from '$lib/subscription/gift.svelte';
  import { session } from '$lib/tool/session.svelte';

  let giftDialog = $state<GiftDialog>();
  let campaignVia = $state(false);

  $effect(() => {
    // Read once, when the page opens: a change of the address later must not reload it.
    const { checkout, giftId, give, campaign } = untrack(() => {
      const q = page.url.searchParams;
      return { checkout: q.get('checkout'), giftId: q.get('gift'), give: q.has('give'), campaign: q.has('campaign') };
    });
    campaignVia = campaign;
    // Back from a campaign's checkout: the trial starts when the webhook says so; ask until then.
    if (campaign) watchClaim(null, () => void loadHub());
    else void loadOffers(true);
    void loadHub().then(() => {
      // Back from Polar's hosted page: the payment may not be confirmed yet.
      if (checkout) watchCheckout();
      if (giftId) {
        watchGift(giftId);
        void giftDialog?.open();
      } else if (give && untrack(() => sub.billing?.giftOffers.length)) {
        // From the shop's "Gift a subscription".
        void giftDialog?.open();
      }
    });
    return () => {
      stopWatching();
      resetSubscription();
      resetGift();
    };
  });

  const billing = $derived(sub.billing);
  const hub = $derived(billing ? hubOf(billing, sub.progress, sub.gifts ?? []) : null);
  const head = $derived(billing && hub ? headline(hub, billing) : null);
  // Without a paid subscription the plans are further down the page.
  const toPlans = $derived(!!hub && hub.canSubscribe && hub.key !== 'unavailable');
  // The chat line: your name with this month's badge and paint (while subscribed and there are any).
  const me = $derived(session.me);
  const myName = $derived(clean(me?.identities[0]?.displayName) || 'You');
  const look = $derived.by(() => {
    const cos = hub?.running ? (sub.progress?.currentCosmetics ?? []) : [];
    const badge = cos.find((c) => c.kind === 'BADGE' && c.badge)?.badge ?? null;
    const paint = cos.find((c) => c.kind !== 'BADGE' && c.paint)?.paint ?? null;
    return badge || paint ? { badge, paint } : null;
  });
</script>

<svelte:head><title>Subscription - cyex.tv</title></svelte:head>

<div class="wrap">
  <div class="sub">
    <header class="hero">
      <div class="copy">
        <h1 class="kicker"><Mark size={18} lit="middle" />Subscription</h1>
        <p class="big" class:wait={!head}>{head?.title ?? ' '}</p>
        <p class="line">{head?.line ?? ' '}</p>
        {#if toPlans || billing?.giftOffers.length}
          <div class="acts">
            {#if toPlans}<a class="ui-btn primary" href="#subscribe-h">See the plans</a>{/if}
            {#if billing?.giftOffers.length}
              <button class="ui-btn secondary" type="button" onclick={() => giftDialog?.open()}><Icon name="gift" size={15} />Gift a subscription</button>
            {/if}
          </div>
        {/if}
        {#if me && look}
          <p class="chat"><span class="tag">In chat</span><PaintedName name={myName} paint={look.paint} badge={look.badge} /><span class="msg">: hi chat</span></p>
        {/if}
      </div>
      <div class="stage" aria-hidden="true">
        <span class="ring r1"></span><span class="ring r2"></span>
        <div class="piece main"><SubArt kind="coin" icon="star" iconSize={52} /></div>
        <div class="piece sat a"><SubArt kind="badge" icon="badge" iconSize={22} /></div>
        <div class="piece sat b"><SubArt kind="paint" icon="brush" iconSize={20} /></div>
      </div>
    </header>

    {#if billing}
      <SubscriptionHub {billing} {campaignVia} />
    {:else if sub.error}
      <Problem cause="server" level={2} onretry={() => loadHub()} />
    {:else}
      <State kind="loading" title="Loading your subscription…" />
    {/if}

    <Benefits meId={session.me?.id ?? null} slots={session.me?.setSlots ?? null} />

    <nav class="more" aria-label="Related">
      <a href="/me/settings/billing"><Icon name="shopping-bag" size={15} />Billing and receipts</a>
      <a href="/shop"><Icon name="tag" size={15} />Shop</a>
      <a href="/redeem"><Icon name="ticket" size={15} />Redeem a code</a>
    </nav>
  </div>
</div>

<GiftDialog bind:this={giftDialog} offers={billing?.giftOffers ?? []} meId={session.me?.id ?? null} />

<style>
  p { margin: 0; }
  /* One centred column: the page has no rails, so its measure is its own. */
  .sub { max-width: 1240px; margin: 0 auto; padding: var(--rail-gap) 0 56px; }

  /* The head: the copy on the left, and on the right a stage running to the card's edges where the
     coin floats in a pool of the accent's light, ringed by two hairline orbits, with a badge and a
     paint further back. */
  .hero { position: relative; display: grid; grid-template-columns: minmax(0, 1fr) minmax(300px, 520px); align-items: stretch; min-height: 360px; margin-bottom: 20px;
    border: 1px solid var(--border); border-radius: var(--radius-card); background: var(--surface); overflow: hidden; }
  .copy { display: grid; align-content: center; justify-items: start; gap: 10px; min-width: 0; padding: 40px 0 40px 40px; }
  .kicker { display: flex; align-items: center; gap: 10px; margin: 0 0 6px; font-size: var(--t-ui); font-weight: 500; color: var(--muted); }
  .big { font-size: var(--t-h2-band); font-weight: 600; line-height: 1.1; letter-spacing: -.03em; overflow-wrap: anywhere; text-wrap: balance; max-width: 18ch; }
  .big.wait { min-height: 1.1em; }
  .line { min-height: 1.55em; max-width: 52ch; font-size: var(--t-ui); line-height: 1.55; color: var(--muted); text-wrap: pretty; }
  .acts { display: flex; flex-wrap: wrap; gap: 8px; margin-top: 14px; }
  .chat { display: inline-flex; align-items: center; max-width: 100%; margin-top: 18px; padding: 8px 12px; border: 1px solid var(--border); border-radius: var(--radius-btn);
    background: var(--bg); font-size: var(--t-small); font-weight: 700; white-space: nowrap; overflow: hidden; }
  .chat .tag { margin-right: 10px; padding-right: 10px; border-right: 1px solid var(--border); font-weight: 500; color: var(--dim); }
  .chat .msg { font-weight: 400; color: var(--text); }

  .stage { position: relative; min-height: 360px; border-left: 1px solid var(--border); overflow: hidden;
    background: radial-gradient(48% 46% at 50% 50%, var(--accent-wash), transparent 72%), var(--bg); }
  .ring { position: absolute; left: 50%; top: 50%; border: 1px solid var(--border); border-radius: 50%; translate: -50% -50%; }
  .r1 { width: 300px; height: 300px; }
  .r2 { width: 430px; height: 430px; opacity: .5; }
  .piece { position: absolute; }
  .main { left: 50%; top: 50%; width: 280px; height: 280px; translate: -50% -50%; }
  /* Further back: smaller, and a little dimmer. */
  .sat { opacity: .9; }
  .a { right: 7%; top: 9%; width: 118px; height: 118px; }
  .b { left: 6%; bottom: 8%; width: 132px; height: 104px; }

  .more { display: flex; flex-wrap: wrap; gap: 4px 24px; margin-top: 28px; padding-top: 16px; border-top: 1px solid var(--border); }
  .more a { display: inline-flex; align-items: center; gap: 6px; min-height: var(--ctl-s); font-size: var(--t-small); color: var(--muted); text-decoration: none; }
  .more a :global(svg) { color: var(--dim); }
  .more a:active { opacity: .6; }
  @media (hover: hover) and (pointer: fine) { .more a:hover { color: var(--text); } }
  :global(html[data-input='touch']) .more a { min-height: 44px; }

  @media (max-width: 899.98px) {
    .hero { grid-template-columns: minmax(0, 1fr); min-height: 0; }
    .copy { padding: 24px 20px 28px; }
    .stage { order: -1; min-height: 220px; border-left: 0; border-bottom: 1px solid var(--border); }
    .main { width: 190px; height: 190px; }
    .r1 { width: 210px; height: 210px; }
    .r2 { width: 300px; height: 300px; }
    .a { right: 10%; width: 84px; height: 84px; }
    .b { left: 8%; width: 96px; height: 76px; }
  }
</style>
