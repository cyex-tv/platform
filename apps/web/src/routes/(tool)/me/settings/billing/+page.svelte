<script lang="ts">
  // Settings → Billing: your renewing subscription, and your orders from the shop (receipts, gifts, codes).
  import LinkRows from '$lib/components/LinkRows.svelte';
  import OrdersPanel from '$lib/shop/OrdersPanel.svelte';
  import SubscriptionPanel from '$lib/shop/SubscriptionPanel.svelte';
  import PageHead from '$lib/tool/PageHead.svelte';
</script>

<svelte:head><title>Billing - cyex.tv</title></svelte:head>

<div class="narrow">
  <PageHead title="Billing" line="Your subscription, and what you bought in the shop, with receipts." />
  <LinkRows items={[{ href: '/me/subscription', label: 'Subscription', hint: 'Your plan, gifts and benefits, or subscribe and gift', icon: 'star' }]} />
  <SubscriptionPanel />
  <OrdersPanel />
</div>
