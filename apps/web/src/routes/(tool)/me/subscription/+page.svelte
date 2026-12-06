<script lang="ts">
  // Your subscription, on a page of its own (no account rail: nothing here but the subscription).
  // A head that says where it stands in one line (renews in, ends in, or the invitation) beside the
  // artwork's star; under it the plan and what you can do with it, the month ladder, this month's
  // cosmetics and your gifts (lib/subscription/SubscriptionHub); then what a subscription gives, one
  // feature box each. This page loads the data, handles coming back from Polar's hosted page
  // (?checkout= for a subscription, ?gift= for a gift, ?campaign= for a campaign's free trial, ADR
  // 0056) and opens the gift dialog for ?give. A campaign offer the account can claim shows first.
  import { untrack } from 'svelte';
  import { loadOffers, stopWatching, watchClaim } from '$lib/campaigns/campaigns.svelte';
  import { page } from '$app/state';
  import Icon from '$lib/components/Icon.svelte';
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
</script>

<svelte:head><title>Subscription - cyex.tv</title></svelte:head>

<div class="wrap">
  <div class="sub">
    <header class="hero">
      <div class="copy">
        <h1 class="kicker">Subscription</h1>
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
      </div>
      <div class="star"><SubArt kind="star" icon="star" iconSize={56} /></div>
    </header>

    {#if billing}
      <SubscriptionHub {billing} {campaignVia} />
    {:else if sub.error}
      <Problem cause="server" level={2} onretry={() => loadHub()} />
    {:else}
      <State kind="loading" title="Loading your subscription…" />
    {/if}

    <Benefits meId={session.me?.id ?? null} />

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

  .hero { display: grid; grid-template-columns: minmax(0, 1fr) minmax(220px, 380px); align-items: center; gap: 24px; min-height: 248px; margin-bottom: 16px; padding: 0 0 0 32px;
    border: 1px solid var(--border); border-radius: var(--radius-card); background: var(--surface); overflow: hidden; }
  .copy { display: grid; justify-items: start; gap: 8px; min-width: 0; padding: 28px 0; }
  .kicker { margin: 0; font-size: var(--t-label, 11px); font-weight: 600; letter-spacing: .06em; text-transform: uppercase; color: var(--dim); }
  .big { font-size: var(--t-h3-sub); font-weight: 600; line-height: 1.15; letter-spacing: -.02em; overflow-wrap: anywhere; }
  .big.wait { min-height: 1.15em; }
  .line { min-height: 1.5em; max-width: 56ch; font-size: var(--t-ui); line-height: 1.5; color: var(--muted); }
  .acts { display: flex; flex-wrap: wrap; gap: 8px; margin-top: 12px; }
  .star { align-self: stretch; min-height: 248px; background: var(--bg); border-left: 1px solid var(--border); }

  .more { display: flex; flex-wrap: wrap; gap: 4px 24px; margin-top: 28px; padding-top: 16px; border-top: 1px solid var(--border); }
  .more a { display: inline-flex; align-items: center; gap: 6px; min-height: var(--ctl-s); font-size: var(--t-small); color: var(--muted); text-decoration: none; }
  .more a :global(svg) { color: var(--dim); }
  .more a:active { opacity: .6; }
  @media (hover: hover) and (pointer: fine) { .more a:hover { color: var(--text); } }

  @media (max-width: 719.98px) {
    .hero { grid-template-columns: minmax(0, 1fr); gap: 0; padding: 0; }
    .copy { padding: 20px; }
    .star { order: -1; min-height: 168px; border-left: 0; border-bottom: 1px solid var(--border); }
  }
</style>
