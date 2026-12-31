<script lang="ts">
  // /redeem: one field. Case, spaces and dashes don't matter, so a code can be typed, pasted from a
  // chat or read off a card. The answer is what the code gave that you didn't own yet, with a link
  // to wear it. A few wrong codes lock the field for a while; the sentence says for how long.
  // Inspector shape: the code as a label/value row and the result as rows on the left, the facts
  // about codes in the right panel (after the page on narrow windows).
  // A code may give days of subscription too: a code with days and a checkout is a free trial (ADR 0055): the answer is a checkout,
  // and the page first says what it is (days free, nothing charged now, renews unless cancelled). The button
  // opens it: Stripe's in a new tab, while a notice over the whole window here (CheckoutHold) says that nothing
  // is added yet and until when the code is held (ADR 0110); entering the same code before then opens the same
  // checkout. The page asks `mySubscription` meanwhile and for a while after the hold's end, and changes to
  // done by itself. Polar's opens as an overlay, else its hosted page. In the tab a checkout sends back
  // (`?trial=<id>`) the page asks until the days run, and a minute without that is not an error.
  // The head is a band with a ticket in 3D on a flat ground (SubArt: lazy, capable wide screens
  // only, a lit plate otherwise): its neon burns brighter once the field holds a whole code, it
  // gives a short shake at a wrong one, and it turns once and flashes when a code gives something;
  // the answer's tick and rows settle in with it. Under reduced motion only the light changes.
  // A code can be shared as a link, /redeem?code=XXXX (ADR 0059): the code goes into this tab's sessionStorage
  // and out of the address at once, and fills the field. Nothing is redeemed until Redeem is pressed; signing in
  // comes back to plain /redeem and the field fills again from storage; a redeem that worked forgets it.
  // A code goes to the account the page names: signed in as someone else in another tab, the page loads again first.
  import { onDestroy, onMount, tick as rendered } from 'svelte';
  import { badgeName } from '$lib/cosmetics/site-name.svelte';
  import { page } from '$app/state';
  import { afterNavigate, replaceState } from '$app/navigation';
  import { ApiError, gql } from '$lib/api';
  import Icon from '$lib/components/Icon.svelte';
  import BadgeIcon from '$lib/cosmetics/BadgeIcon.svelte';
  import PaintedName from '$lib/cosmetics/PaintedName.svelte';
  import { loadOwned } from '$lib/cosmetics/store.svelte';
  import { clean } from '$lib/format';
  import { keyKeeper } from '$lib/idempotency';
  import type { RedeemCodeMutation } from '$lib/gql/graphql';
  import { MY_SUBSCRIPTION, REDEEM_CODE, type HubBilling } from '$lib/queries';
  import { sectionHref } from '$lib/profile/rows';
  import InspectorLayout from '$lib/shell/InspectorLayout.svelte';
  import LinkRows from '$lib/components/LinkRows.svelte';
  import PanelBlock from '$lib/components/PanelBlock.svelte';
  import { codeProblem, forgetSharedCode, keepSharedCode, lockoutMinutes, normaliseCode, plausibleCode, redeemKind, redeemMessage, safeCheckoutUrl, sharedCode, tidyCode } from '$lib/shop/shop';
  import { openPayment, type PolarEvent } from '$lib/shop/polar';
  import CheckoutHold from '$lib/shop/CheckoutHold.svelte';
  import { holdWatch, trialStarted, watchTrial } from '$lib/shop/trial';
  import { daysText } from '$lib/subscription/hub';
  import { dateTime } from '$lib/format';
  import { stillMe, watchAccount } from '$lib/tool/same-account';
  import { session } from '$lib/tool/session.svelte';
  import SubArt from '$lib/subscription/SubArt.svelte';
  import { still } from '$lib/motion';
  import Mark from '$lib/components/Mark.svelte';

  let code = $state('');

  // A shared link's code: kept for this tab, taken out of the address, and put in the field. Never sent on its own.
  // On a first load the router can't replace the address until it has started (an effect, or even
  // afterNavigate, runs before that, and the throw stopped the page): the field fills at once, and
  // the address loses the code a moment later.
  afterNavigate(() => {
    const linkCode = page.url.searchParams.get('code');
    if (linkCode === null) return;
    code = keepSharedCode(linkCode);
    const url = new URL(page.url);
    url.searchParams.delete('code');
    setTimeout(() => {
      try {
        replaceState(url, page.state);
      } catch {
        /* the address keeps the code; the field is filled either way */
      }
    });
  });
  // Back from signing in (or a reload): the kept code fills an empty field.
  onMount(() => {
    if (!code) code = sharedCode();
  });
  let busy = $state(false);
  let problem = $state<string | null>(null);
  // A few words for the status line ("Invalid code", "Already used"), shown while `problem` is.
  let problemKind = $state<string | null>(null);
  let result = $state<RedeemCodeMutation['redeemCode'] | null>(null);
  let lockedUntil = $state(0);
  let now = $state(Date.now());
  let tick: ReturnType<typeof setInterval> | undefined;
  let input = $state<HTMLInputElement>();
  const keys = keyKeeper();
  // A free trial's steps: its explanation, Polar's window open, the code held while the checkout is in another tab (`ended`
  // once that time is over), waiting for the confirmation, confirmed, or still waiting after a minute.
  let trial = $state<'ready' | 'paying' | 'held' | 'ended' | 'confirming' | 'done' | 'slow' | null>(null);
  // The notice over the window while the code is held; `holdUrl` is the checked address of its checkout.
  let holdOpen = $state(false);
  let holdBlocked = $state(false);
  let holdUrl = $state('');
  // The subscription as it was before the checkout, so days that ran already don't read as the reward.
  let before: HubBilling | null = null;
  let trialClosed = $state(false);
  let trialFailed = $state(false);
  let trialUntil = $state<string | null>(null);
  let stopWatch: (() => void) | undefined;

  const me = $derived(session.me);
  const known = $derived(session.known);
  $effect(() => watchAccount(() => session.me?.id, () => trial === 'paying'));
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
      problem = codeProblem(normalised);
      problemKind = 'Check the code';
      input?.focus();
      return;
    }
    busy = true;
    try {
      if (!(await stillMe())) return;
      // The same code tried again (after a timeout, say) sends the same key: redeemed once.
      result = (await gql(REDEEM_CODE, { code: normalised, idempotencyKey: keys.key(normalised) })).redeemCode;
      keys.done();
      // With a checkout the code stays in the field: entering it again is how the person comes back.
      if (!result.checkout) forget();
      if (result.checkout) {
        trialClosed = false;
        trialFailed = false;
        trial = 'ready';
        before = null;
        void gql(MY_SUBSCRIPTION, {}).then((r) => (before = r.mySubscription), () => {});
        void explain();
      } else if (me) loadOwned(me.id, true, true).catch(() => {});
    } catch (err) {
      problem = redeemMessage(err);
      problemKind = redeemKind(err);
      if (err instanceof ApiError && err.code === 'locked_out') lock(lockoutMinutes(err.message) ?? 5);
      input?.focus();
    } finally {
      busy = false;
    }
  }

  // The explanation comes in under the ticket, past the edge of a laptop's or phone's window: bring all of it,
  // with its button, into view and put the keyboard there.
  async function explain() {
    await rendered();
    trialTitle?.focus({ preventScroll: true });
    trialTitle?.closest('section')?.scrollIntoView?.({ block: 'center', behavior: still() ? 'auto' : 'smooth' });
  }

  function forget() {
    code = '';
    forgetSharedCode();
  }

  // The line on the page changes with the state; the keyboard's place on it goes along.
  function show(next: 'done' | 'ended') {
    const here = !!trialTitle && document.activeElement === trialTitle;
    trial = next;
    if (here) void rendered().then(() => trialTitle?.focus());
  }

  function started(b: HubBilling) {
    // Access lasts a day past the first payment's date; the date to show is that payment's.
    trialUntil = b.renewsAt ?? b.paidUntil;
    show('done');
    forget();
    if (me) void loadOwned(me.id, true, true).catch(() => {});
  }

  // Waiting for the provider: the subscription runs once its webhook arrives. Back from a checkout's own page
  // (`returned`) there is no reading from before it, so a running trial is the answer.
  function confirm(returned = false) {
    trial = 'confirming';
    stopWatch?.();
    stopWatch = watchTrial(started, () => (trial = 'slow'), { confirmed: (b) => trialStarted(returned ? null : before, b) });
  }

  // Stripe's checkout goes to a new tab, opened inside the click so it isn't blocked; the code is held meanwhile.
  // Not `noopener`: with it the browser never says whether the tab opened.
  function openHeld() {
    const tab = window.open(holdUrl, '_blank');
    if (tab) tab.opener = null;
    holdBlocked = !tab;
    holdOpen = true;
  }
  function hold(url: string, heldUntil: string) {
    holdUrl = url;
    openHeld();
    trial = 'held';
    stopWatch?.();
    // Still asked after "Finish later" and for a while past the hold: a checkout finished in time counts.
    stopWatch = watchTrial(started, () => {}, { ...holdWatch(heldUntil), confirmed: (b) => trialStarted(before, b) });
  }
  $effect(() => {
    if (trial !== 'held' || !result?.checkout) return;
    const until = Date.parse(result.checkout.heldUntil);
    const timer = setInterval(() => {
      if (Date.now() >= until) show('ended');
    }, 1000);
    return () => clearInterval(timer);
  });
  let trialTitle = $state<HTMLElement>();
  async function closeHold() {
    holdOpen = false;
    await rendered();
    // The button that opened it is gone: on to the field, or the line that says where things stand.
    if (trial === 'ended') input?.focus();
    else if (document.activeElement === document.body) trialTitle?.focus();
  }
  // Signed out meanwhile, here or in another tab: nothing left to ask or to show.
  $effect(() => {
    if (!known || (me && !session.ended)) return;
    stopWatch?.();
    holdOpen = false;
    trial = null;
    result = null;
  });

  async function startTrial(c: NonNullable<RedeemCodeMutation['redeemCode']['checkout']>) {
    const url = safeCheckoutUrl(c.checkoutUrl);
    if (!url) {
      trialFailed = true;
      return;
    }
    trialClosed = false;
    trialFailed = false;
    if (c.provider === 'stripe') {
      hold(url, c.heldUntil);
      return;
    }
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
      await openPayment(url, onevent);
    } catch {
      location.assign(url);
    }
  }

  // Back from the checkout's own page: /redeem?trial=<checkout id>.
  let resumed = false;
  $effect(() => {
    if (!me || resumed || !page.url.searchParams.has('trial')) return;
    resumed = true;
    confirm(true);
    // Out of the address, so a reload doesn't ask again. The router can't replace it before it has started.
    const url = new URL(page.url);
    url.searchParams.delete('trial');
    setTimeout(() => {
      try {
        replaceState(url, page.state);
      } catch {
        /* the address keeps it; only a reload asks again */
      }
    });
  });

  const gave = $derived(result ? result.badges.length + result.paints.length : 0);

  const GIVES = [
    { kind: 'badge', title: 'Badges', text: 'A badge beside your name in chat.' },
    { kind: 'paint', title: 'Name paints', text: 'Colour for your name, seen by everyone with the extension.' },
    { kind: 'coin', title: 'Subscription days', text: 'Free days of subscription on your account.' },
  ] as const;

  // The ticket's answers (look only): a success to celebrate, and a shake for each wrong code.
  const won = $derived(trial === 'done' ? 'trial' : result && !result.checkout && (gave || result.subscriptionDays) ? result : null);
  let stage = $state<HTMLElement>();
  // How brightly the floating pieces burn: dim while locked or after a wrong code, bright once a whole code is in.
  const art = $derived(locked ? 0.5 : problem ? 0.75 : ready ? 1.5 : 1);
  $effect(() => {
    if (!problem || !stage || still()) return;
    stage.animate([{ translate: '0' }, { translate: '-7px' }, { translate: '6px' }, { translate: '-4px' }, { translate: '2px' }, { translate: '0' }], { duration: 420, easing: 'ease-out' });
  });
</script>

<svelte:head>
  <title>Redeem a code - cyex.tv</title>
  <!-- No link preview (the layout leaves it out for `meta: null`): a shared link may carry a code. -->
  <meta name="robots" content="noindex" />
</svelte:head>

{#snippet facts()}
  <PanelBlock title="About codes">
    <dl class="kv">
      <dt>Letter case</dt><dd>Not case-sensitive</dd>
      <dt>Spaces and dashes</dt><dd>Ignored</dd>
      <dt>Account</dt><dd><bdi>{me ? clean(me.identities[0]?.displayName) || 'Your account' : 'Your account'}</bdi></dd>
      <dt>Many wrong codes</dt><dd>Short pause</dd>
      <dt>Status</dt><dd class="mono">{locked ? `Locked ${Math.max(1, Math.ceil((lockedUntil - now) / 60_000))} min` : 'Ready'}</dd>
    </dl>
  </PanelBlock>
  <PanelBlock title="More">
    <LinkRows
      items={[
        { href: '/shop', label: 'Shop', icon: 'shopping-bag' },
        ...(me ? [{ href: sectionHref(me.id, 'cosmetics'), label: 'Your cosmetics', icon: 'sparkles' as const }] : []),
        { href: '/help/what-are-cosmetics', label: 'About badges and paints', icon: 'scroll' },
      ]}
    />
  </PanelBlock>
{/snippet}

<InspectorLayout title="Redeem" label="About codes" panel={facts} narrow="after">
  {#snippet head()}
    <!-- One stage across the column: the copy, and the ticket that is the form, with the pieces a code
         can give floating round it at different depths. -->
    <div class="stage-room">
    <section class="stage" class:won aria-labelledby="redeem-title">
      <div class="float f-badge" aria-hidden="true"><SubArt kind="badge" level={art} burst={won} /></div>
      <div class="float f-coin" aria-hidden="true"><SubArt kind="coin" level={art} burst={won} /></div>
      <div class="float f-paint" aria-hidden="true"><SubArt kind="paint" level={art} burst={won} /></div>

      <div class="intro">
        <h1 class="title" id="redeem-title">Redeem a code</h1>
        <p class="line">Enter a code from a stream, giveaway, or friend. Letters and digits, case doesn’t matter.</p>
        <a class="btn btn-s" href="/shop"><Icon name="shopping-bag" size={15} />Shop</a>
      </div>

      <div class="tk-wrap" bind:this={stage}>
        {#if !known}
          <div class="ticket skeleton" aria-busy="true" aria-label="Loading…"><span class="bar s"></span><span class="bar"></span></div>
        {:else if !me}
          <div class="ticket">
            <div class="tk-main">
              <p class="tk-kicker"><Mark size={18} lit="middle" />cyex.tv code</p>
              <p class="tk-code ghost" aria-hidden="true">K7QX9MPA</p>
              <p class="hint">Sign in to redeem a code to your account.</p>
            </div>
            <div class="tk-stub"><a class="btn btn-primary go" href="/signin?back={encodeURIComponent('/redeem')}">Sign in</a></div>
          </div>
        {:else}
          <form class="ticket form" class:ready={ready && !locked && !problem} class:wrong={!!problem} class:locked onsubmit={submit} novalidate>
            <div class="tk-main">
              <p class="tk-kicker"><Mark size={18} lit="middle" /><label class="rl" for="redeem-code">Code</label></p>
              <input id="redeem-code" class="tk-code" bind:this={input} value={code} oninput={(e) => {
                code = tidyCode(e.currentTarget.value);
                // Blank input tidies to '' (no change for the state): the field itself must drop it.
                if (e.currentTarget.value !== code) e.currentTarget.value = code;
              }} autocomplete="off" autocapitalize="characters"
                spellcheck="false" placeholder="K7QX9MPA" disabled={locked} aria-invalid={problem ? 'true' : undefined} aria-describedby={problem ? 'redeem-problem' : 'redeem-hint'} />
              {#if problem}<p class="problem" id="redeem-problem" role="alert">{problem}</p>{:else}<p class="hint" id="redeem-hint">The reward goes to {clean(me.identities[0]?.displayName) || 'your account'}.</p>{/if}
            </div>
            <div class="tk-stub">
              <button class="btn btn-primary go" type="submit" disabled={busy || locked}>{busy ? 'Checking…' : 'Redeem'}{#if !busy}<span class="arrow"><Icon name="arrow-right" size={16} /></span>{/if}</button>
              <span class="tk-state" class:on={ready && !locked && !problem} class:bad={!!problem}><span class="dot" aria-hidden="true"></span>{locked ? `Locked ${Math.max(1, Math.ceil((lockedUntil - now) / 60_000))} min` : problem ? (problemKind ?? 'Didn’t go through') : ready ? 'Ready to redeem' : 'Waiting for a code'}</span>
            </div>
            {#if won}<span class="stamp" aria-hidden="true"><Icon name="check" size={16} stroke={2.6} />Redeemed</span>{/if}
          </form>
        {/if}
      </div>
    </section>
    </div>
  {/snippet}

  {#if me && trial}
    <section class="sec result" class:won={trial === 'done'} aria-labelledby="trial-h" role="status">
      {#if trial === 'done'}
        <h2 class="label" id="trial-h" bind:this={trialTitle} tabindex="-1"><Icon name="check" size={13} stroke={2.4} />Added to your account</h2>
        <p class="sub">Your free trial has started.{trialUntil ? ` Free until ${dateTime(trialUntil)}.` : ''}</p>
        <div class="actions"><a class="btn btn-s btn-primary" href="/me/subscription">Open subscription</a></div>
      {:else if trial === 'confirming' || trial === 'slow'}
        <h2 class="label" id="trial-h"><Icon name="ticket" size={13} />Waiting for confirmation</h2>
        {#if trial === 'slow'}
          <p class="sub">This can take a moment. Your free days will show on the subscription page once it’s confirmed.</p>
          <div class="actions"><a class="btn btn-s btn-primary" href="/me/subscription">Open subscription</a></div>
        {:else}
          <p class="sub">If you finished the checkout, the free days start as soon as it’s confirmed.</p>
        {/if}
      {:else if trial === 'held' && result?.checkout}
        <h2 class="label" id="trial-h" bind:this={trialTitle} tabindex="-1"><Icon name="ticket" size={13} />Your code is held</h2>
        <p class="sub">Nothing is added until you finish the checkout. The code is held for you until {dateTime(result.checkout.heldUntil)}; enter it again before then to continue.</p>
        <div class="actions"><button class="btn btn-s btn-primary" type="button" onclick={openHeld}>Open checkout again</button></div>
      {:else if trial === 'ended'}
        <h2 class="label" id="trial-h" bind:this={trialTitle} tabindex="-1"><Icon name="ticket" size={13} />The code is no longer held for you</h2>
        <p class="sub">If you didn’t finish the checkout, nothing was added and nothing was charged. In about 10 minutes you can enter the code again, if it still works.</p>
      {:else if result?.checkout}
        {@const c = result.checkout}
        {@const n = result.subscriptionDays ?? 0}
        <h2 class="label" id="trial-h" bind:this={trialTitle} tabindex="-1"><Icon name="ticket" size={13} />Start your free trial</h2>
        <p class="sub"><bdi>{clean(result.name)}</bdi> gives {n ? `${daysText(n)}` : 'free days'} of subscription. You add your payment details at checkout, and nothing is charged now.</p>
        {#if c.freeUntil}
          <p class="sub">The days come after the time you still have, so it’s free until {dateTime(c.freeUntil)}.{c.replaces ? ' It takes over the subscription you have now, which isn’t charged again.' : ''}</p>
        {/if}
        {#if c.renews}
          <p class="sub">After {c.freeUntil ? 'that' : n ? `the ${daysText(n)}` : 'the free days'} it renews at the regular {c.plan === 'YEARLY' ? 'yearly' : 'monthly'} price unless you cancel before then. You can cancel any time on the <a href="/me/subscription">subscription page</a>.</p>
        {:else}
          <p class="sub">It doesn’t renew: after {c.freeUntil ? 'that' : n ? `the ${daysText(n)}` : 'the free days'} it ends by itself, and there’s nothing to cancel.</p>
        {/if}
        <p class="hint">{c.provider === 'stripe' ? 'The checkout opens in a new tab. ' : ''}The code is held for you until {dateTime(c.heldUntil)}. Nothing is added until you finish the checkout; enter the code again before then to continue. Our <a href="/terms#shop" target="_blank" rel="noopener">terms</a> apply.</p>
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
    <section class="sec result" class:won={gave || result.subscriptionDays} aria-labelledby="gave-h" role="status">
      {#if gave || result.subscriptionDays}
        <h2 class="label" id="gave-h"><Icon name="check" size={13} stroke={2.4} />Added to your account<span class="n">{gave + (result.subscriptionDays ? 1 : 0)}</span></h2>
        {#if result.subscriptionDays}
          <p class="sub">Subscription: {result.subscriptionDays} {result.subscriptionDays === 1 ? 'day' : 'days'} added{result.subscriptionEndsAt ? `, now until ${dateTime(result.subscriptionEndsAt)}` : ''}.</p>
        {/if}
        {#if gave}<p class="sub"><bdi>{clean(result.name)}</bdi> unlocked {gave === 1 ? 'this item' : 'these items'}:</p>{/if}
        <ul class="rows">
          {#each result.badges as b (b.id)}
            <li><span class="sizes"><span class="px"><BadgeIcon badge={b} size={18} /></span><span class="px"><BadgeIcon badge={b} size={36} label /></span></span><span class="nm"><bdi>{clean(badgeName(b))}</bdi></span><span class="kind">Badge</span></li>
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
  {#if !result && !trial}
    <!-- What a code can give, each with its piece of the artwork: decoration and a short guide. -->
    <section class="sec gives" aria-labelledby="gives-h">
      <h2 class="label" id="gives-h">What a code can give</h2>
      <ul class="cards">
        {#each GIVES as g (g.kind)}
          <li class="card">
            <span class="mini" aria-hidden="true"><SubArt kind={g.kind} /></span>
            <span class="ct"><span class="t">{g.title}</span><span class="d">{g.text}</span></span>
          </li>
        {/each}
      </ul>
    </section>
  {/if}
</InspectorLayout>

{#if me && result?.checkout && holdUrl}
  <CheckoutHold open={holdOpen} name={result.name} days={result.subscriptionDays ?? 0} heldUntil={result.checkout.heldUntil} url={holdUrl} blocked={holdBlocked}
    state={trial === 'done' ? 'done' : trial === 'ended' ? 'ended' : 'waiting'} until={trialUntil} onreopen={openHeld} onclose={closeHold} />
{/if}

<style>
  p, h2 { margin: 0; }
  /* The stage: one composed band across the column. The copy on the left, the ticket (the form
     itself) on the right, the pieces a code can give floating round it on a flat ground. Its height is fixed by
     its content, never by the 3D, so nothing moves when the pieces arrive. */
  .stage { position: relative; display: grid; grid-template-columns: minmax(0, .8fr) minmax(0, 1.2fr); align-items: center; gap: 32px 56px; min-height: 460px;
    margin: var(--rail-gap) 0 32px; padding: 48px 56px; border: 1px solid var(--border); border-radius: var(--radius-card); overflow: clip; isolation: isolate;
    background: var(--surface); }
  .float { position: absolute; z-index: -1; pointer-events: none; }
  .f-badge { left: 41%; top: 3%; width: 120px; height: 120px; opacity: .9; }
  .f-coin { right: 2%; top: 1.5%; width: 150px; height: 150px; }
  .f-paint { right: 8%; bottom: 4%; width: 150px; height: 110px; opacity: .9; }
  .intro { display: grid; justify-items: start; gap: 12px; min-width: 0; }
  .title { margin: 0; font-size: var(--t-h2); font-weight: 600; line-height: 1.02; letter-spacing: -.04em; text-wrap: balance; max-width: 10ch; }
  .line { max-width: 40ch; font-size: var(--t-ui); line-height: 1.55; color: var(--muted); text-wrap: pretty; }
  .intro .btn { margin-top: 6px; }
  .intro .btn :global(svg) { color: var(--muted); }

  /* The ticket: the page's own card (a raised surface, a hairline, the card radius) with a small
     half-round notch at both ends of its perforation, cut with masks so the stage shows through.
     The code is typed into a recessed slot, the Redeem button sits on the stub. Lit only by state:
     an accent hairline when a code is ready, red when it was wrong. */
  .tk-wrap { position: relative; min-width: 0; filter: drop-shadow(0 24px 36px rgb(0 0 0 / .28)); }
  .ticket { --stub: 208px; --n: 10px; --edge: var(--border-strong); position: relative; display: grid; grid-template-columns: minmax(0, 1fr) var(--stub); min-height: 208px;
    border: 1px solid var(--edge); border-radius: var(--radius-card); background: var(--elevated);
    transition: border-color var(--fast) var(--ease);
    -webkit-mask: radial-gradient(circle var(--n) at calc(100% - var(--stub)) 0, #0000 98%, #000), radial-gradient(circle var(--n) at calc(100% - var(--stub)) 100%, #0000 98%, #000);
    -webkit-mask-composite: source-in;
    mask: radial-gradient(circle var(--n) at calc(100% - var(--stub)) 0, #0000 98%, #000), radial-gradient(circle var(--n) at calc(100% - var(--stub)) 100%, #0000 98%, #000);
    mask-composite: intersect; }
  .ticket.ready { --edge: var(--accent-border); }
  .ticket.wrong { --edge: var(--red); }
  /* The mask cuts the notches through the border: an arc in the edge colour closes each one, so a
     red or lit outline runs all the way round. */
  .ticket::before, .ticket::after { content: ''; position: absolute; z-index: 1; left: calc(100% - var(--stub) - var(--n)); width: calc(2 * var(--n) + 2px); aspect-ratio: 1;
    box-sizing: border-box; border: 1px solid var(--edge); border-radius: 50%; pointer-events: none; transition: border-color var(--fast) var(--ease); }
  .ticket::before { top: calc(-1px - var(--n) - 1px); }
  .ticket::after { bottom: calc(-1px - var(--n) - 1px); }
  .ticket.locked { opacity: .7; }
  .tk-main { display: grid; align-content: center; gap: 10px; min-width: 0; padding: 28px 32px; }
  .tk-kicker { display: flex; align-items: center; gap: 8px; font-size: var(--t-label); font-weight: 700; letter-spacing: .06em; text-transform: uppercase; color: var(--dim); }
  .tk-kicker .rl { font: inherit; color: inherit; }
  /* The code: large mono in a recessed slot, the field it is; focus lights the slot's edge. */
  .tk-code { box-sizing: border-box; width: 100%; min-width: 0; height: 64px; margin: 0; padding: 0 18px; border: 1px solid var(--border); border-radius: var(--radius-btn); background: var(--bg);
    color: var(--text); font-family: var(--font-mono); font-size: clamp(24px, 2.2vw, 34px); font-weight: 600; letter-spacing: .18em; line-height: 1; text-transform: uppercase;
    transition: border-color var(--fast); }
  .tk-code::placeholder { color: var(--dim); opacity: .5; }
  .tk-code:focus { outline: none; border-color: var(--accent-border); }
  .wrong .tk-code, .wrong .tk-code:focus { border-color: var(--red); }
  .tk-code:focus-visible { outline: 2px solid var(--focus-ring); outline-offset: 2px; }
  .tk-code:disabled { color: var(--dim); }
  .tk-code.ghost { display: flex; align-items: center; color: var(--dim); opacity: .55; }
  .tk-stub { display: grid; align-content: center; justify-items: stretch; gap: 12px; padding: 24px; border-left: 1px dashed var(--border-strong); background: var(--surface); text-align: center; }
  .go { justify-content: center; height: 48px; font-size: var(--t-ui); }
  .tk-state { display: inline-flex; align-items: center; justify-content: center; gap: 6px; font-size: var(--t-fine); color: var(--dim); font-variant-numeric: tabular-nums; }
  .tk-state .dot { width: 6px; height: 6px; border-radius: 50%; background: var(--border-strong); transition: background-color var(--fast); }
  .tk-state.on { color: var(--muted); }
  .tk-state.on .dot { background: var(--accent); }
  .tk-state.bad { color: var(--red); }
  .tk-state.bad .dot { background: var(--red); }
  /* A code that gave something is stamped. */
  .stamp { position: absolute; right: calc(var(--stub) + 24px); top: 18px; display: inline-flex; align-items: center; gap: 6px; padding: 6px 12px;
    border: 2px solid var(--accent-text); border-radius: var(--radius-btn); color: var(--accent-text); font-size: var(--t-small); font-weight: 700; letter-spacing: .08em; text-transform: uppercase;
    rotate: -6deg; animation: stamp .5s var(--ease) both; }
  @keyframes stamp { from { opacity: 0; scale: 1.6; } to { opacity: 1; scale: 1; } }

  /* The stage stacks by its own width, so it reads the same with the rail beside it or below. */
  .stage-room { container-type: inline-size; }
  @container (max-width: 899.98px) {
    .stage { grid-template-columns: minmax(0, 1fr); padding: 40px; }
    /* Stacked, the copy runs under where the badge floated: it goes, the coin and the paint stay clear of the text. */
    .f-badge { display: none; }
  }
  @media (max-width: 719.98px) {
    .stage { min-height: 0; padding: 24px 16px; gap: 24px; }
    .float { display: none; }
    /* The stub sits below: the two notches move to the ends of its perforation. */
    .ticket { --sh: 124px; grid-template-columns: minmax(0, 1fr);
      -webkit-mask: radial-gradient(circle var(--n) at 0 calc(100% - var(--sh)), #0000 98%, #000), radial-gradient(circle var(--n) at 100% calc(100% - var(--sh)), #0000 98%, #000);
      -webkit-mask-composite: source-in;
      mask: radial-gradient(circle var(--n) at 0 calc(100% - var(--sh)), #0000 98%, #000), radial-gradient(circle var(--n) at 100% calc(100% - var(--sh)), #0000 98%, #000);
      mask-composite: intersect; }
    .ticket::before, .ticket::after { top: calc(100% - var(--sh) - var(--n)); bottom: auto; }
    .ticket::before { left: calc(-1px - var(--n) - 1px); }
    .ticket::after { left: auto; right: calc(-1px - var(--n) - 1px); }
    .tk-main { padding: 22px 24px 16px; }
    .tk-stub { box-sizing: border-box; height: var(--sh); padding: 16px 24px; border-left: 0; border-top: 1px dashed var(--border-strong); }
    .stamp { right: 18px; top: 14px; }
  }
  /* Flat sections: an uppercase label on a hairline, label/value rows, no boxes. */
  .sec { display: grid; gap: 10px; max-width: 720px; }
  .sec + .sec { margin-top: 32px; }
  .label { display: flex; align-items: center; gap: 6px; min-height: 40px; border-bottom: 1px solid var(--border);
    font-size: var(--t-label, 11px); font-weight: 600; letter-spacing: .06em; text-transform: uppercase; color: var(--dim); }
  .label :global(svg) { color: var(--accent-text); }
  .n { font-family: var(--font-mono); letter-spacing: 0; font-variant-numeric: tabular-nums; }
  .hint, .sub { font-size: var(--t-small); color: var(--muted); }
  .hint a, .sub a { color: var(--text); text-decoration: underline; text-decoration-color: var(--border-strong); text-underline-offset: 2px; }
  #trial-h:focus { outline: none; } /* focused by script only: nothing to press */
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
  /* Loading: the ticket's shape, so nothing moves when it arrives. */
  .skeleton { display: grid; align-content: center; gap: 14px; padding: 28px 40px; grid-template-columns: minmax(0, 1fr); }
  .bar { display: block; height: 48px; border-radius: var(--radius); background: var(--surface-2); }
  .bar.s { width: 120px; height: 14px; }
  .gives { margin-top: 40px; max-width: none; }
  .cards { list-style: none; margin: 0; padding: 0; display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); gap: 16px; }
  .card { display: grid; grid-template-rows: 180px auto; min-width: 0; border: 1px solid var(--border); border-radius: var(--radius-card); background: var(--surface); overflow: hidden; }
  .mini { display: block; border-bottom: 1px solid var(--border); background: var(--bg); }
  .ct { display: grid; gap: 4px; padding: 16px 20px 18px; min-width: 0; }
  .ct .t { font-size: var(--t-h3); font-weight: 600; letter-spacing: -.015em; }
  .ct .d { font-size: var(--t-small); line-height: 1.5; color: var(--muted); }
  @media (max-width: 719.98px) {
    .cards { grid-template-columns: minmax(0, 1fr); gap: 10px; }
    .card { grid-template-rows: none; grid-template-columns: 96px minmax(0, 1fr); align-items: center; }
    .mini { height: 96px; border-bottom: 0; border-right: 1px solid var(--border); }
  }
  /* A success: the tick pops in, the rows follow one after another. */
  .won .label :global(svg) { animation: pop .45s var(--ease) both; }
  /* The answer to a code that gave something: its own lit card, a larger heading, the tick on the accent. */
  .result.won { padding: 4px 18px 18px; border: 1px solid var(--accent-border); border-radius: var(--radius-card);
    background: var(--surface); }
  .won .label { gap: 10px; min-height: 56px; font-size: var(--t-h3); font-weight: 600; letter-spacing: -.015em; text-transform: none; color: var(--text); }
  .won .label :global(svg) { box-sizing: content-box; padding: 5px; border-radius: 50%; background: var(--accent); color: var(--accent-ink); }
  .won .rows { border-top: 0; }
  .won .rows li, .won > .sub, .won .actions { animation: rise .5s var(--ease) both; }
  .won .rows li:nth-child(2) { animation-delay: 70ms; }
  .won .rows li:nth-child(3) { animation-delay: 140ms; }
  .won .rows li:nth-child(n + 4) { animation-delay: 210ms; }
  .won .actions { animation-delay: 240ms; }
  @keyframes pop { from { opacity: 0; scale: .6; } 60% { scale: 1.15; } to { opacity: 1; scale: 1; } }
  @keyframes rise { from { opacity: 0; translate: 0 10px; } }
  @media (prefers-reduced-motion: reduce) {
    .won .label :global(svg), .won .rows li, .won > .sub, .won .actions { animation: fade .3s linear both; }
    @keyframes fade { from { opacity: 0; } }
  }
  :global(html[data-motion='reduce']) .won :is(.label :global(svg), .rows li, .sub, .actions) { animation: none; }
  :global(html[data-motion='reduce']) .stamp { animation: none; }
  @media (prefers-reduced-motion: reduce) { :global(html:not([data-motion='full'])) .stamp { animation: none; } }
</style>
