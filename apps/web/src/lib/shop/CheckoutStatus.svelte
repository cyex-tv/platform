<script lang="ts">
  // Where a purchase stands, once the payment window is open: a calm progress state while Paddle
  // and the webhook do their part, then "it's yours" with a link to equip it, or what went wrong.
  // One flat section (PAYMENT, hairlines) holding the site's one state pattern, announced to screen readers.
  import { onMount } from 'svelte';
  import Problem from '$lib/components/Problem.svelte';
  import State from '$lib/components/State.svelte';
  import { clean } from '$lib/format';
  import { lineFor, price } from './shop';
  import { sectionHref } from '$lib/profile/rows';
  import { session } from '$lib/tool/session.svelte';
  import { again, checkAgain, dismiss, flow, resume, retry } from './checkout.svelte';

  onMount(() => {
    resume();
  });

  // A cart order names itself by a summary ("Gold badge + 2 more") and lists its lines when paid.
  const lines = $derived(flow.order?.cart ? (flow.order.lines ?? []) : []);
  const item = $derived(clean(flow.order?.cart ? flow.order.itemName : flow.purchase?.itemName) || 'your item');
  const to = $derived(clean(flow.purchase?.to ?? flow.purchase?.gift?.login));
  const gift = $derived(!!flow.purchase?.gift || !!flow.purchase?.to || !!flow.purchase?.resumedGift);
  // A cart with gifts says where they went; its own items still go to your Cosmetics.
  const gifts = $derived(lines.some((l) => l.gift));
  const mine = $derived(lines.some((l) => !l.gift));
</script>

{#if flow.phase === 'paying'}
  <div class="status"><h2 class="label">Payment</h2><State bare kind="loading" title="Waiting for payment…">
    Complete your payment in the checkout window. This page will update automatically.
    {#snippet actions()}<button class="btn btn-s" type="button" onclick={dismiss}>Stop waiting</button>{/snippet}
  </State></div>
{:else if flow.phase === 'confirming'}
  <div class="status"><h2 class="label">Payment</h2><State bare kind="loading" title="Confirming your payment…">
    This usually takes a few seconds.
    {#snippet actions()}<button class="btn btn-s" type="button" onclick={dismiss}>Stop waiting</button>{/snippet}
  </State></div>
{:else if flow.phase === 'slow'}
  <div class="status"><h2 class="label">Payment</h2><State bare kind="loading" title="Still confirming…">
    Confirmation is taking longer than usual. You can safely leave this page; <bdi>{item}</bdi> will appear in {gift ? 'their' : 'your'} Cosmetics and your orders once confirmed.
    {#snippet actions()}<button class="btn btn-s" type="button" onclick={dismiss}>Dismiss</button>{/snippet}
  </State></div>
{:else if flow.phase === 'stalled'}
  <div class="status"><h2 class="label">Payment</h2><State bare title="Payment not confirmed yet">
    We haven’t received confirmation yet. If your payment went through, <bdi>{item}</bdi> will appear in {gift ? 'their' : 'your'} Cosmetics and your orders automatically.
    {#snippet actions()}
      <button class="btn btn-s btn-primary" type="button" onclick={checkAgain}>Check again</button>
      <button class="btn btn-s" type="button" onclick={dismiss}>Dismiss</button>
    {/snippet}
  </State></div>
{:else if flow.phase === 'cancelled'}
  <div class="status"><h2 class="label">Payment</h2><State bare title="Checkout closed">
    Nothing was charged. You can reopen checkout to finish your purchase.
    {#snippet actions()}
      <button class="btn btn-s btn-primary" type="button" onclick={again}>Reopen checkout</button>
      <button class="btn btn-s" type="button" onclick={dismiss}>Dismiss</button>
    {/snippet}
  </State></div>
{:else if flow.phase === 'paid'}
  <div class="status"><h2 class="label">Payment</h2><State bare title={gift ? 'Gift sent' : 'Purchase complete'}>
    {#if lines.length}
      {#if gifts && mine}Your items have been added to your Cosmetics, and your gifts sent. They can equip them in Cosmetics.
      {:else if gifts}Your gifts have been sent. They can equip them in Cosmetics.
      {:else}Your order has been added to your Cosmetics. Equip it there to use it in chat.{/if}
      <span class="lines" role="list" aria-label="In this order">
        {#each lines as l (l.id)}
          <span role="listitem" class="ln"><span class="nm"><bdi>{clean(l.itemName)}</bdi>{#if gifts}<span class="for"><bdi>{clean(lineFor(l))}</bdi></span>{/if}</span><span class="amt">{price(l.amountCents, flow.order?.currency ?? 'EUR')}</span></span>
        {/each}
      </span>
    {:else if gift}
      <bdi>{item}</bdi> has been sent to <bdi>{to || 'them'}</bdi>. They can equip it in Cosmetics.
    {:else}
      <bdi>{item}</bdi> has been added to your Cosmetics. Equip it there to use it in chat.
    {/if}
    {#snippet actions()}
      {#if !gift && session.me}<a class="btn btn-s btn-primary" href={sectionHref(session.me.id, 'cosmetics')}>Equip in Cosmetics</a>{/if}
      <button class="btn btn-s" type="button" onclick={dismiss}>Continue shopping</button>
    {/snippet}
  </State></div>
{:else if flow.phase === 'failed'}
  <div class="status"><h2 class="label">Payment</h2>
    <Problem cause="payment" body={flow.error ?? undefined} onretry={flow.purchase ? retry : undefined} home={{ href: '/shop', label: 'Back to shop' }} onhome={dismiss} />
  </div>
{/if}

<style>
  /* A floating panel over the page (bottom right; full width on phones), so the shop doesn't move
     when a payment starts, closes or finishes. Below dialogs and the payment window, above the page. */
  .status { position: fixed; z-index: var(--z-pop); right: 20px; bottom: calc(20px + env(safe-area-inset-bottom, 0px));
    width: min(400px, calc(100vw - 32px)); max-height: calc(100dvh - 120px); overflow-y: auto; overscroll-behavior: contain;
    display: grid; padding: 0 16px; background: var(--elevated); border: 1px solid var(--border-strong); border-radius: 3px;
    box-shadow: var(--shadow-pop); animation: status-in .2s var(--ease, ease-out); }
  @keyframes status-in { from { opacity: 0; transform: translateY(8px) scale(.98); } }
  @media (max-width: 520px) { .status { right: 16px; bottom: calc(16px + env(safe-area-inset-bottom, 0px)); } }
  @media (prefers-reduced-motion: reduce) { .status { animation: none; } }
  .label { display: flex; align-items: center; min-height: 40px; margin: 0; font-size: var(--t-label, 11px); font-weight: 600; letter-spacing: .06em;
    text-transform: uppercase; color: var(--dim); border-bottom: 1px solid var(--border); }
  .status :global(.state.bare) { justify-items: start; text-align: left; padding: 14px 0 16px; }
  .lines { margin: 12px 0 0; display: grid; width: min(420px, 100%); border-top: 1px solid var(--border); text-align: left; }
  .lines .ln { display: flex; justify-content: space-between; gap: 16px; padding: 8px 0; border-bottom: 1px solid var(--border); font-size: var(--t-small); }
  .lines .nm { display: grid; gap: 2px; min-width: 0; overflow-wrap: anywhere; }
  .lines .for { font-size: var(--t-fine); color: var(--muted); }
  .lines .amt { flex: none; font-family: var(--font-mono); font-variant-numeric: tabular-nums; font-weight: 600; }
  .status :global(.state.bare .actions) { justify-content: flex-start; }
</style>
