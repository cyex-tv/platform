<script lang="ts">
  // Your subscription: the plan and what it gives, or the offer to subscribe, and gifts (given and
  // received). In your profile's frame (rail left, the page, a panel with the benefit links). The
  // work is in lib/subscription; this page loads it, handles coming back from Polar's hosted page
  // (?checkout= for a subscription, ?gift= for a gift) and holds the head and the panel.
  import { untrack } from 'svelte';
  import { page } from '$app/state';
  import Icon from '$lib/components/Icon.svelte';
  import LinkRows from '$lib/components/LinkRows.svelte';
  import PanelBlock from '$lib/components/PanelBlock.svelte';
  import Problem from '$lib/components/Problem.svelte';
  import State from '$lib/components/State.svelte';
  import MeFrame from '$lib/profile/MeFrame.svelte';
  import { sectionHref } from '$lib/profile/rows';
  import { loadHub, resetSubscription, subscription as sub, watchCheckout } from '$lib/shop/subscription.svelte';
  import { hubOf } from '$lib/subscription/hub';
  import GiftDialog from '$lib/subscription/GiftDialog.svelte';
  import SubscriptionHub from '$lib/subscription/SubscriptionHub.svelte';
  import { resetGift, watchGift } from '$lib/subscription/gift.svelte';
  import PageHead from '$lib/tool/PageHead.svelte';
  import { session } from '$lib/tool/session.svelte';

  let giftDialog = $state<GiftDialog>();

  $effect(() => {
    // Read once, when the page opens: a change of the address later must not reload it.
    const { checkout, giftId } = untrack(() => ({ checkout: page.url.searchParams.get('checkout'), giftId: page.url.searchParams.get('gift') }));
    void loadHub().then(() => {
      // Back from Polar's hosted page: the payment may not be confirmed yet.
      if (checkout) watchCheckout();
      if (giftId) {
        watchGift(giftId);
        void giftDialog?.open();
      }
    });
    return () => {
      resetSubscription();
      resetGift();
    };
  });

  const billing = $derived(sub.billing);
  const hub = $derived(billing ? hubOf(billing, sub.progress, sub.gifts ?? []) : null);
  const line = $derived(
    !hub
      ? ''
      : hub.running
        ? 'Your plan, what it gives you, and your gifts.'
        : 'Subscribe, or gift a subscription to someone.',
  );
</script>

<svelte:head><title>Subscription - cyex.tv</title></svelte:head>

{#snippet head()}
  <PageHead title="Subscription" {line}>
    {#snippet actions()}
      {#if billing?.giftOffers.length}
        <button class="ui-btn secondary" type="button" onclick={() => giftDialog?.open()}><Icon name="gift" size={15} />Gift a subscription</button>
      {/if}
    {/snippet}
  </PageHead>
{/snippet}

{#snippet side()}
  <PanelBlock title="Benefits">
    <LinkRows
      items={[
        { href: '/me/sets', label: 'Larger personal emote set', hint: 'More room for your own emotes', icon: 'layers' },
        { href: session.me ? sectionHref(session.me.id, 'avatar') : '/me/cosmetics', label: 'Animated profile pictures', hint: 'Pick one on your profile', icon: 'circle-user' },
        { href: session.me ? sectionHref(session.me.id, 'cosmetics') : '/me/cosmetics', label: 'Subscriber badges', hint: 'More as your months add up', icon: 'badge' },
        { href: session.me ? sectionHref(session.me.id, 'cosmetics') : '/me/cosmetics', label: 'Subscriber namepaints', hint: 'More as your months add up', icon: 'brush' },
      ]}
    />
  </PanelBlock>
  <PanelBlock title="Related">
    <LinkRows
      items={[
        { href: '/me/settings/billing', label: 'Billing', hint: 'Purchases and receipts', icon: 'shopping-bag' },
        { href: '/shop', label: 'Shop', icon: 'tag' },
      ]}
    />
  </PanelBlock>
{/snippet}

<MeFrame title="Subscription" label="About your subscription" panel={side} {head} narrow="after">
  {#if billing}
    <SubscriptionHub {billing} />
  {:else if sub.error}
    <Problem cause="server" level={2} onretry={() => loadHub()} />
  {:else}
    <State kind="loading" title="Loading your subscription…" />
  {/if}
</MeFrame>

<GiftDialog bind:this={giftDialog} offers={billing?.giftOffers ?? []} meId={session.me?.id ?? null} />
