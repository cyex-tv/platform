<script lang="ts">
  // Where a purchase stands, once the payment window is open: a calm progress state while the payment
  // provider and the webhook do their part, then "it's yours" with a link to equip it, or what went wrong. When
  // it had sold out before the payment arrived it says so, and that the money goes back.
  // One flat section (PAYMENT, hairlines) holding the site's one state pattern, announced to screen readers.
  import { onMount } from 'svelte';
  import Problem from '$lib/components/Problem.svelte';
  import State from '$lib/components/State.svelte';
  import { clean } from '$lib/format';
  import { lineFor, lineMissing, lineStatusText, price, type LineStatus } from './shop';
  import { sectionHref } from '$lib/profile/rows';
  import { session } from '$lib/tool/session.svelte';
  import { again, checkAgain, dismiss, flow, resume, retry } from './checkout.svelte';

  onMount(() => {
    resume();
  });

  // A cart order names itself by a summary ("Gold badge + 2 more") and lists its lines when paid; a
  // gift of one item (a cart of one line too) is said in a sentence.
  const lines = $derived(flow.order?.cart && !flow.purchase?.gift ? (flow.order.lines ?? []) : []);
  const item = $derived(clean(flow.order?.cart ? flow.order.itemName : flow.purchase?.itemName) || 'your item');
  const to = $derived(clean(flow.purchase?.to));
  const gift = $derived(!!flow.purchase?.gift || !!flow.purchase?.to || !!flow.purchase?.resumedGift);
  // A cart with gifts says where they went; its own items still go to your Cosmetics. What couldn't be
  // given is marked in the list.
  const gifts = $derived(lines.some((l) => l.gift));
  const arrived = $derived(lines.filter((l) => !lineMissing(l)));
  const sent = $derived(arrived.some((l) => l.gift));
  const mine = $derived(arrived.some((l) => !l.gift));
  const part = $derived(arrived.length < lines.length);
</script>

<!-- The shop's own mark for a payment's state: a bag in a tile, with a small badge for how it stands
     (a check once paid, a gift ribbon for gifts, a clock while it waits, a dash once closed or when nothing came of it). -->
{#snippet seal(state: 'paid' | 'gift' | 'wait' | 'closed')}
  <span class="seal" data-state={state} aria-hidden="true">
    <svg class="bag" viewBox="0 0 24 24"><path d="M5.5 8h13l-1 12.5h-11L5.5 8Z" /><path d="M9 10.5V7a3 3 0 0 1 6 0v3.5" /></svg>
    <span class="badge">
      <svg viewBox="0 0 16 16">
        {#if state === 'paid'}<path d="M4.5 8.2 7 10.5l4.5-5" />
        {:else if state === 'gift'}<path d="M3.5 7h9v5.5h-9zM3 5h10v2H3zM8 5v7.5M8 5C6.8 3 5 3 5 4.2S6.8 5 8 5c1.2 0 3-.6 3-.8S9.2 3 8 5" />
        {:else if state === 'wait'}<circle cx="8" cy="8" r="4.5" /><path d="M8 5.8V8l1.6 1" />
        {:else}<path d="M5 8h6" />{/if}
      </svg>
    </span>
  </span>
{/snippet}
{#snippet sealPaid()}{@render seal('paid')}{/snippet}
{#snippet sealGift()}{@render seal('gift')}{/snippet}
{#snippet sealWait()}{@render seal('wait')}{/snippet}
{#snippet sealClosed()}{@render seal('closed')}{/snippet}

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
  <div class="status"><h2 class="label">Payment</h2><State bare title="Payment not confirmed yet" mark={sealWait}>
    Once payment is confirmed, <bdi>{item}</bdi> will appear in {gift ? 'the recipient’s' : 'your'} Cosmetics and your orders.
    {#snippet actions()}
      <button class="btn btn-s btn-primary" type="button" onclick={checkAgain}>Check again</button>
      <button class="btn btn-s" type="button" onclick={dismiss}>Dismiss</button>
    {/snippet}
  </State></div>
{:else if flow.phase === 'cancelled'}
  <div class="status"><h2 class="label">Payment</h2><State bare title="Checkout closed" mark={sealClosed}>
    Nothing was charged. You can reopen checkout to finish your purchase.
    {#snippet actions()}
      <button class="btn btn-s btn-primary" type="button" onclick={again}>Reopen checkout</button>
      <button class="btn btn-s" type="button" onclick={dismiss}>Dismiss</button>
    {/snippet}
  </State></div>
{:else if flow.phase === 'paid'}
  <div class="status"><h2 class="label">Payment</h2><State bare title={part ? 'Part of your order arrived' : gift ? 'Gift sent' : 'Purchase complete'} mark={gift || (sent && !mine) ? sealGift : sealPaid}>
    {#if lines.length}
      {#if part}
        {#if sent && mine}Your items were added to your Cosmetics and your gifts sent{:else if sent}Your gifts were sent{:else}Your items were added to your Cosmetics{/if},
        except for what’s marked here. That had most likely sold out before your payment arrived.
      {:else if sent && mine}Your items have been added to your Cosmetics, and your gifts sent. They can equip them in Cosmetics.
      {:else if sent}Your gifts have been sent. They can equip them in Cosmetics.
      {:else}Your order has been added to your Cosmetics. Equip it there to use it in chat.{/if}
      <span class="lines" role="list" aria-label="In this order">
        {#each lines as l (l.id)}
          <span role="listitem" class="ln"><span class="nm"><bdi>{clean(l.itemName)}</bdi>{#if gifts}<span class="for"><bdi>{clean(lineFor(l))}</bdi></span>{/if}{#if lineMissing(l)}<span class="for">{lineStatusText(l.status as LineStatus)}</span>{/if}</span><span class="amt">{price(l.amountCents, flow.order?.currency ?? 'EUR')}</span></span>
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
{:else if flow.phase === 'undelivered'}
  <!-- The API says when one item had sold out; of a cart's line (a gift is one too) only that it gave nothing. -->
  <div class="status"><h2 class="label">Payment</h2><State bare role="alert" title={!flow.order?.cart ? 'Sold out before your payment arrived' : gift ? 'Your gift couldn’t be delivered' : 'Your order couldn’t be delivered'} mark={sealClosed}>
    {#if !flow.order?.cart}<bdi>{item}</bdi> went to someone else first.
    {:else}{#if gift}<bdi>{item}</bdi>{:else}Everything in it{/if} had most likely sold out before your payment arrived.{/if}
    {flow.order?.status === 'REFUNDED' ? 'Your money was sent back.' : flow.order?.cart ? 'You’ll get your money back.' : 'Your money is on its way back to you.'}
    {#snippet actions()}
      <a class="btn btn-s btn-primary" href="/me/settings/billing">Your orders</a>
      <button class="btn btn-s" type="button" onclick={dismiss}>Continue shopping</button>
    {/snippet}
  </State></div>
{:else if flow.phase === 'failed'}
  <div class="status"><h2 class="label">Payment</h2>
    <Problem cause="payment" body={flow.error ?? undefined} onretry={flow.purchase && !flow.purchase.unknownRecipient ? retry : undefined} home={{ href: '/shop', label: 'Back to shop' }} onhome={dismiss} />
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
  @media (max-width: 639.98px) { .status { right: 16px; bottom: calc(16px + env(safe-area-inset-bottom, 0px)); } }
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
  .seal { position: relative; display: grid; place-items: center; width: 40px; height: 40px; margin-bottom: 2px;
    background: var(--surface-2); border: 1px solid var(--border-strong); border-radius: 3px; }
  .seal svg { fill: none; stroke-linecap: round; stroke-linejoin: round; }
  .seal .bag { width: 22px; height: 22px; stroke: var(--text); stroke-width: 1.6; }
  .seal .badge { position: absolute; right: -6px; bottom: -6px; display: grid; place-items: center; width: 18px; height: 18px;
    border-radius: 50%; background: var(--elevated); border: 1px solid var(--border-strong); }
  .seal .badge svg { width: 12px; height: 12px; stroke: var(--dim); stroke-width: 1.7; }
  .seal[data-state='paid'] .badge, .seal[data-state='gift'] .badge { border-color: var(--green); }
  .seal[data-state='paid'] .badge svg, .seal[data-state='gift'] .badge svg { stroke: var(--green); }
</style>
