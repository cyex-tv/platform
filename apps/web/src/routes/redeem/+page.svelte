<script lang="ts">
  // /redeem: one field. Case, spaces and dashes don't matter, so a code can be typed, pasted from a
  // chat or read off a card. The answer is what the code gave that you didn't own yet, with a link
  // to wear it. A few wrong codes lock the field for a while; the sentence says for how long.
  // Inspector shape: the code as a label/value row and the result as rows on the left, the facts
  // about codes in the right panel (after the page on narrow windows).
  // A code may give days of subscription too, and a checkout-gated code (ADR 0047) answers a Paddle
  // checkout instead: nothing is given until it completes. The page opens Paddle's checkout (or its
  // hosted page) and says the rewards arrive once Paddle confirms it.
  // A code with days and no checkout of its own is a free trial (ADR 0055): the answer is Polar's checkout,
  // and the page first says what it is (days free, nothing charged now, renews unless cancelled). The button
  // opens it (overlay, else the hosted page); back from the overlay, or from Polar's page at `?trial=<id>`,
  // the page asks `mySubscription` until the days run, and a minute without that is not an error.
  // A code can be shared as a link, /redeem?code=XXXX (ADR 0059): the field is filled with it, nothing is
  // redeemed until Redeem is pressed, signing in comes back to the same link, and a redeem that worked takes
  // the code out of the address so a reload doesn't try it again.
  import { onDestroy } from 'svelte';
  import { page } from '$app/state';
  import { replaceState } from '$app/navigation';
  import { ApiError, gql } from '$lib/api';
  import Icon from '$lib/components/Icon.svelte';
  import BadgeIcon from '$lib/cosmetics/BadgeIcon.svelte';
  import PaintedName from '$lib/cosmetics/PaintedName.svelte';
  import { loadOwned } from '$lib/cosmetics/store.svelte';
  import { clean } from '$lib/format';
  import { keyKeeper } from '$lib/idempotency';
  import type { RedeemCodeMutation } from '$lib/gql/graphql';
  import { REDEEM_CODE } from '$lib/queries';
  import { sectionHref } from '$lib/profile/rows';
  import InspectorLayout from '$lib/shell/InspectorLayout.svelte';
  import LinkRows from '$lib/components/LinkRows.svelte';
  import PanelBlock from '$lib/components/PanelBlock.svelte';
  import { lockoutMinutes, normaliseCode, plausibleCode, redeemMessage, safeCheckoutUrl, tidyCode } from '$lib/shop/shop';
  import { openPaddle } from '$lib/shop/paddle';
  import { openPolar, type PolarEvent } from '$lib/shop/polar';
  import { watchTrial } from '$lib/shop/trial';
  import { daysText } from '$lib/subscription/hub';
  import { dateTime } from '$lib/format';
  import { session } from '$lib/tool/session.svelte';

  let code = $state('');
  let busy = $state(false);
  let problem = $state<string | null>(null);
  let result = $state<RedeemCodeMutation['redeemCode'] | null>(null);
  let lockedUntil = $state(0);
  let now = $state(Date.now());
  let tick: ReturnType<typeof setInterval> | undefined;
  let input = $state<HTMLInputElement>();
  const keys = keyKeeper();
  // A checkout-gated code's checkout: opening, open, done (Paddle said so), closed, or it failed to open.
  let pay = $state<'idle' | 'opening' | 'open' | 'done' | 'closed' | 'failed'>('idle');

  // A free trial's steps: its explanation, Polar's window open, waiting for Polar, confirmed, or still waiting after a minute.
  let trial = $state<'ready' | 'paying' | 'confirming' | 'done' | 'slow' | null>(null);
  let trialClosed = $state(false);
  let trialFailed = $state(false);
  let trialUntil = $state<string | null>(null);
  let stopWatch: (() => void) | undefined;

  // A shared link's code fills the field once; it is never sent on its own.
  const shared = page.url.searchParams.get('code');
  if (shared) code = tidyCode(shared.trim().slice(0, 80));
  // Signing in comes back here with the code still in the address.
  const signInBack = $derived(`/redeem${shared ? `?code=${encodeURIComponent(shared)}` : ''}`);

  /** Takes `?code=` out of the address after a redeem that worked, so a reload doesn't try it again. */
  function forgetSharedCode() {
    if (!page.url.searchParams.has('code')) return;
    const url = new URL(page.url);
    url.searchParams.delete('code');
    try {
      replaceState(url, page.state);
    } catch {
      history.replaceState(history.state, '', url);
    }
  }

  const me = $derived(session.me);
  const known = $derived(session.known);
  const locked = $derived(lockedUntil > now);
  const normalised = $derived(normaliseCode(code));
  const ready = $derived(plausibleCode(normalised));

  function lock(minutes: number) {
    lockedUntil = Date.now() + minutes * 60_000;
    now = Date.now();
    clearInterval(tick);
    tick = setInterval(() => {
      now = Date.now();
      if (now >= lockedUntil) {
        clearInterval(tick);
        problem = null;
      }
    }, 1000);
  }
  onDestroy(() => {
    clearInterval(tick);
    stopWatch?.();
  });

  async function submit(e: SubmitEvent) {
    e.preventDefault();
    if (busy || locked) return;
    problem = null;
    result = null;
    trial = null;
    stopWatch?.();
    if (!ready) {
      problem = normalised ? 'That code is too short. Check for typos and try again.' : 'Enter a code.';
      input?.focus();
      return;
    }
    busy = true;
    try {
      // The same code tried again (after a timeout, say) sends the same key: redeemed once.
      result = (await gql(REDEEM_CODE, { code: normalised, idempotencyKey: keys.key(normalised) })).redeemCode;
      keys.done();
      code = '';
      forgetSharedCode();
      pay = 'idle';
      if (result.checkout?.provider === 'polar') {
        trialClosed = false;
        trialFailed = false;
        trial = 'ready';
      } else if (result.checkout) void startCheckout(result.checkout);
      else if (me) loadOwned(me.id, true, true).catch(() => {});
    } catch (err) {
      problem = redeemMessage(err);
      if (err instanceof ApiError && err.code === 'locked_out') lock(lockoutMinutes(err.message) ?? 5);
      input?.focus();
    } finally {
      busy = false;
    }
  }

  async function startCheckout(c: NonNullable<RedeemCodeMutation['redeemCode']['checkout']>) {
    // The hosted page when there is no client token (Paddle's overlay needs one).
    const url = safeCheckoutUrl(c.checkoutUrl);
    if (!c.clientToken) {
      if (url) location.assign(url);
      else pay = 'done'; // the dev mock completes its checkouts at once
      return;
    }
    pay = 'opening';
    try {
      await openPaddle({ transactionId: c.transactionId, clientToken: c.clientToken, environment: c.environment }, (e) => {
        if (e.name === 'checkout.completed') {
          pay = 'done';
          if (me) setTimeout(() => loadOwned(me.id, true, true).catch(() => {}), 3000);
        } else if (e.name === 'checkout.closed' && pay !== 'done') pay = 'closed';
        else if (e.name === 'checkout.error') pay = 'failed';
      });
      if (pay === 'opening') pay = 'open';
    } catch {
      pay = url ? 'open' : 'failed';
      if (url) location.assign(url);
    }
  }

  // Waiting for Polar: the subscription runs once its webhook arrives.
  function confirm() {
    trial = 'confirming';
    stopWatch?.();
    stopWatch = watchTrial(
      (b) => {
        trialUntil = b.paidUntil;
        trial = 'done';
        if (me) void loadOwned(me.id, true, true).catch(() => {});
      },
      () => (trial = 'slow'),
    );
  }

  async function startTrial(c: NonNullable<RedeemCodeMutation['redeemCode']['checkout']>) {
    const url = safeCheckoutUrl(c.checkoutUrl);
    if (!url) {
      trialFailed = true;
      return;
    }
    trialClosed = false;
    trialFailed = false;
    trial = 'paying';
    const onevent = (e: PolarEvent) => {
      if (e.name === 'success') confirm();
      else if (trial === 'paying') {
        // Closed without paying: back to the explanation.
        trialClosed = true;
        trial = 'ready';
      }
    };
    try {
      await openPolar(url, onevent);
    } catch {
      location.assign(url);
    }
  }

  // Back from Polar's hosted page: /redeem?trial=<checkout id>.
  let resumed = false;
  $effect(() => {
    if (!me || resumed || !page.url.searchParams.has('trial')) return;
    resumed = true;
    confirm();
  });

  const gave = $derived(result ? result.badges.length + result.paints.length : 0);
</script>

<svelte:head>
  <title>Redeem a code - cyex.tv</title>
  <meta name="description" content="Redeem a cyex.tv code for chat badges and name paints." />
</svelte:head>

{#snippet facts()}
  <PanelBlock title="About codes">
    <dl class="kv">
      <dt>Letter case</dt><dd>Not case-sensitive</dd>
      <dt>Spaces and dashes</dt><dd>Ignored</dd>
      <dt>Account</dt><dd><bdi>{me ? clean(me.identities[0]?.displayName) || 'Your account' : 'Your account'}</bdi></dd>
      <dt>Failed attempts</dt><dd>Temporarily locked</dd>
      <dt>Status</dt><dd class="mono">{locked ? `Locked ${Math.max(1, Math.ceil((lockedUntil - now) / 60_000))} min` : 'Ready'}</dd>
    </dl>
  </PanelBlock>
  <PanelBlock title="More">
    <LinkRows
      items={[
        { href: '/shop', label: 'Shop', icon: 'shopping-bag' },
        ...(me ? [{ href: sectionHref(me.id, 'cosmetics'), label: 'Your cosmetics', icon: 'sparkles' as const }] : []),
        { href: '/help#what-are-cosmetics', label: 'About badges and paints', icon: 'scroll' },
      ]}
    />
  </PanelBlock>
{/snippet}

<InspectorLayout title="Redeem" label="About codes" panel={facts} narrow="after">
  {#snippet head()}
    <header class="page-head head">
      <div>
        <h1 class="page-title">Redeem a code</h1>
        <p class="line">Enter a code from a stream, giveaway, or friend. Case, spaces, and dashes don’t matter.</p>
      </div>
      <a class="btn btn-s" href="/shop"><Icon name="shopping-bag" size={15} />Shop</a>
    </header>
  {/snippet}

  <section class="sec" aria-labelledby="code-h">
    <h2 class="label" id="code-h">Your code</h2>
    {#if !known}
      <div class="row skeleton" aria-busy="true" aria-label="Loading…"><span class="bar s"></span><span class="bar"></span><span class="bar b"></span></div>
    {:else if !me}
      <div class="row signin">
        <p class="sub">Sign in to redeem a code to your account.</p>
        <a class="btn btn-s btn-primary" href="/signin?back={encodeURIComponent(signInBack)}">Sign in</a>
      </div>
    {:else}
      <form class="form" onsubmit={submit} novalidate>
        <div class="row field">
          <label class="rl" for="redeem-code">Code</label>
          <input id="redeem-code" class="ui-input mono" bind:this={input} value={code} oninput={(e) => (code = tidyCode(e.currentTarget.value))} autocomplete="off" autocapitalize="characters"
            spellcheck="false" maxlength="80" placeholder="K7PX2QMWRT" disabled={locked} aria-invalid={problem ? 'true' : undefined} aria-describedby={problem ? 'redeem-problem' : 'redeem-hint'} />
          <button class="btn btn-s btn-primary" type="submit" disabled={busy || locked}>{busy ? 'Checking…' : 'Redeem'}</button>
        </div>
        {#if problem}<p class="problem" id="redeem-problem" role="alert">{problem}</p>{:else}<p class="hint" id="redeem-hint">Items will be added to {clean(me.identities[0]?.displayName) || 'your account'} immediately.</p>{/if}
      </form>
    {/if}
  </section>

  {#if me && trial}
    <section class="sec result" aria-labelledby="trial-h" role="status">
      {#if trial === 'done'}
        <h2 class="label" id="trial-h"><Icon name="check" size={13} stroke={2.4} />Added to your account</h2>
        <p class="sub">Subscription: your free trial has started{result?.subscriptionDays ? `, ${daysText(result.subscriptionDays)} free` : ''}{trialUntil ? `, running until ${dateTime(trialUntil)}` : ''}.</p>
        <div class="actions"><a class="btn btn-s btn-primary" href="/me/subscription">Open subscription</a></div>
      {:else if trial === 'confirming' || trial === 'slow'}
        <h2 class="label" id="trial-h"><Icon name="ticket" size={13} />Waiting for Polar to confirm</h2>
        {#if trial === 'slow'}
          <p class="sub">This can take a moment. Your free days will show on the subscription page once Polar confirms it.</p>
          <div class="actions"><a class="btn btn-s btn-primary" href="/me/subscription">Open subscription</a></div>
        {:else}
          <p class="sub">Your payment details are in. The free days start as soon as Polar confirms it.</p>
        {/if}
      {:else if result?.checkout}
        {@const c = result.checkout}
        {@const n = result.subscriptionDays ?? 0}
        <h2 class="label" id="trial-h"><Icon name="ticket" size={13} />Start your free trial</h2>
        <p class="sub"><bdi>{clean(result.name)}</bdi> gives {n ? `${daysText(n)}` : 'free days'} of subscription. Polar takes your payment details, and nothing is charged now.</p>
        <p class="sub">After {n ? `the ${daysText(n)}` : 'the free days'} it renews at the regular monthly price unless you cancel before then. You can cancel any time on the <a href="/me/subscription">subscription page</a>.</p>
        <p class="hint">Your use of the code is held until {dateTime(c.heldUntil)}. Redeem it again to reopen the same checkout.</p>
        {#if trialFailed}<p class="problem" role="alert">The checkout couldn’t open. Try again in a moment.</p>{/if}
        {#if trialClosed}<p class="hint">The checkout was closed before it finished. Nothing was charged.</p>{/if}
        <div class="actions">
          <button class="btn btn-s btn-primary" type="button" disabled={trial === 'paying'} onclick={() => startTrial(c)}>{trial === 'paying' ? 'Opening…' : 'Continue to checkout'}</button>
          <button class="btn btn-s" type="button" disabled={trial === 'paying'} onclick={() => { trial = null; result = null; input?.focus(); }}>Not now</button>
        </div>
      {/if}
    </section>
  {/if}

  {#if me && result && !trial}
    <section class="sec result" aria-labelledby="gave-h" role="status">
      {#if result.checkout}
        {@const c = result.checkout}
        <h2 class="label" id="gave-h"><Icon name="ticket" size={13} />One more step</h2>
        {#if pay === 'done'}
          <p class="sub">Checkout complete. <bdi>{clean(result.name)}</bdi> {result.subscriptionDays ? `gives ${result.subscriptionDays} days of subscription and its items` : 'gives its items'}; they arrive on your account in a moment.</p>
          <div class="actions"><a class="btn btn-s btn-primary" href={sectionHref(me.id, 'cosmetics')}>Open Cosmetics</a></div>
        {:else}
          <p class="sub">
            <bdi>{clean(result.name)}</bdi> needs a quick checkout with Paddle, our payment provider, before it gives
            {result.subscriptionDays ? `${result.subscriptionDays} days of subscription and its items` : 'its items'}. Paddle shows what, if anything, is charged before you confirm.
          </p>
          <p class="sub">Your use of the code is held until {dateTime(c.heldUntil)}. Redeem it again to reopen the same checkout.</p>
          {#if pay === 'failed'}<p class="problem" role="alert">The checkout couldn’t open. Try again in a moment.</p>{/if}
          {#if pay === 'closed'}<p class="hint">The checkout was closed before it finished. Nothing was given yet.</p>{/if}
          <div class="actions">
            <button class="btn btn-s btn-primary" type="button" disabled={pay === 'opening'} onclick={() => startCheckout(c)}>{pay === 'opening' ? 'Opening…' : 'Continue to checkout'}</button>
          </div>
        {/if}
      {:else if gave || result.subscriptionDays}
        <h2 class="label" id="gave-h"><Icon name="check" size={13} stroke={2.4} />Added to your account<span class="n">{gave + (result.subscriptionDays ? 1 : 0)}</span></h2>
        {#if result.subscriptionDays}
          <p class="sub">Subscription: {result.subscriptionDays} {result.subscriptionDays === 1 ? 'day' : 'days'} added{result.subscriptionEndsAt ? `, now until ${dateTime(result.subscriptionEndsAt)}` : ''}.</p>
        {/if}
        {#if gave}<p class="sub"><bdi>{clean(result.name)}</bdi> unlocked {gave === 1 ? 'this item' : 'these items'}:</p>{/if}
        <ul class="rows">
          {#each result.badges as b (b.id)}
            <li><span class="sizes"><span class="px"><BadgeIcon badge={b} size={18} /></span><span class="px"><BadgeIcon badge={b} size={36} label /></span></span><span class="nm"><bdi>{clean(b.name)}</bdi></span><span class="kind">Badge</span></li>
          {/each}
          {#each result.paints as p (p.id)}
            <li><span class="pt"><PaintedName name={clean(me.identities[0]?.displayName) || p.name} paint={p} /></span><span class="nm sub-nm"><bdi>{clean(p.name)}</bdi></span><span class="kind">Paint</span></li>
          {/each}
        </ul>
        {#if gave}<div class="actions"><a class="btn btn-s btn-primary" href={sectionHref(me.id, 'cosmetics')}>Equip {gave === 1 ? 'it' : 'them'} in Cosmetics</a></div>{/if}
      {:else}
        <h2 class="label" id="gave-h">Already owned</h2>
        <p class="sub">That code is valid, but you already own everything in <bdi>{clean(result.name)}</bdi>.</p>
      {/if}
    </section>
  {/if}
</InspectorLayout>

<style>
  p, h2 { margin: 0; }
  .head { display: flex; align-items: flex-start; justify-content: space-between; gap: 16px; padding-bottom: 20px; }
  .head > div { min-width: 0; }
  .head .btn { flex: none; }
  @media (max-width: 639.98px) { .head { flex-direction: column; gap: 12px; } }
  .line { margin-top: 6px; max-width: 56ch; font-size: var(--t-ui); line-height: 1.55; color: var(--muted); }
  .head .btn :global(svg) { color: var(--muted); }
  /* Flat sections: an uppercase label on a hairline, label/value rows, no boxes. */
  .sec { display: grid; gap: 10px; max-width: 720px; }
  .sec + .sec { margin-top: 32px; }
  .label { display: flex; align-items: center; gap: 6px; min-height: 40px; border-bottom: 1px solid var(--border);
    font-size: var(--t-label, 11px); font-weight: 600; letter-spacing: .06em; text-transform: uppercase; color: var(--dim); }
  .label :global(svg) { color: var(--accent-text); }
  .n { font-family: var(--font-mono); letter-spacing: 0; font-variant-numeric: tabular-nums; }
  .form { display: grid; gap: 8px; }
  .row { display: grid; grid-template-columns: 96px minmax(0, 1fr) auto; align-items: center; gap: 12px; min-height: 60px; padding: 4px 0 12px;
    border-bottom: 1px solid var(--border); }
  .row.signin { grid-template-columns: minmax(0, 1fr) auto; }
  .rl { font-size: var(--t-small); color: var(--muted); }
  .mono { font-family: var(--font-mono); letter-spacing: .04em; }
  .hint, .sub { font-size: var(--t-small); color: var(--muted); }
  .problem { font-size: var(--t-small); color: var(--red); }
  .actions { display: flex; gap: 8px; }
  .rows { list-style: none; margin: 0; padding: 0; display: grid; border-top: 1px solid var(--border); }
  .rows li { display: flex; align-items: center; gap: 12px; min-height: 56px; min-width: 0; border-bottom: 1px solid var(--border); }
  .sizes { display: flex; align-items: flex-end; gap: 8px; flex: none; }
  .px { display: grid; place-items: end center; flex: none; min-width: 36px; height: 40px; }
  .nm { flex: 1; min-width: 0; font-size: var(--t-small); font-weight: 600; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .sub-nm { font-weight: 500; color: var(--muted); }
  .pt { flex: none; max-width: 55%; min-width: 0; font-size: var(--t-ui); font-weight: 700; overflow: hidden; }
  .kind { flex: none; font-size: var(--t-fine); color: var(--dim); text-transform: uppercase; letter-spacing: .06em; font-weight: 600; }
  /* Loading: the row's shape, so nothing moves when it arrives. */
  .skeleton { min-height: 60px; }
  .bar { display: block; height: 40px; border-radius: var(--radius); background: var(--surface-2); }
  .bar.s { width: 48px; height: 12px; }
  .bar.b { width: 96px; }
  @media (max-width: 639.98px) {
    .row { grid-template-columns: minmax(0, 1fr) auto; }
    .rl { grid-column: 1 / -1; }
  }
</style>
