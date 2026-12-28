<script lang="ts">
  // The subscription page's content, for every state of hub.ts: the plan and what you can do with
  // it (cancel, resume, manage billing), this month's cosmetics, the month ladder, the gifts you
  // were given, and, without a paid subscription, the offer. It reads and changes the store in
  // lib/shop/subscription.svelte.ts; paying happens in Polar's window and is confirmed by asking.
  // A campaign's free trial (ADR 0056), when the account has one to claim, comes first.
  import FactRows from '$lib/components/FactRows.svelte';
  import Icon from '$lib/components/Icon.svelte';
  import RetryNote from '$lib/components/RetryNote.svelte';
  import Section from '$lib/components/Section.svelte';
  import State from '$lib/components/State.svelte';
  import HubCosmetic from './HubCosmetic.svelte';
  import { date, dateTime } from '$lib/format';
  import Confirm from '$lib/tool/Confirm.svelte';
  import CampaignOffer from '$lib/campaigns/CampaignOffer.svelte';
  import { cancel, changePlan, keepPlan, loadHub, move, openPortal, resume, subscribe, subscription as sub } from '$lib/shop/subscription.svelte';
  import type { HubBilling } from '$lib/queries';
  import { session } from '$lib/tool/session.svelte';
  import { daysText, hasPrice, hubOf, monthCosmetics, offerOf, offerPrice, planName, slotsText } from './hub';
  import LadderProgress from './LadderProgress.svelte';
  import PlanOffer from './PlanOffer.svelte';
  import ReceivedGifts from './ReceivedGifts.svelte';

  // `campaignVia`: back from a campaign's checkout (?campaign=), so an offer the account can't take says why.
  let { billing, campaignVia = false }: { billing: HubBilling; campaignVia?: boolean } = $props();

  const hub = $derived(hubOf(billing, sub.progress, sub.gifts ?? []));
  const p = $derived(sub.progress);
  const waiting = $derived(sub.phase === 'confirming' || sub.phase === 'slow');
  const busy = $derived(sub.phase !== 'idle');
  const own = $derived(offerOf(billing, billing.plan ?? 'MONTHLY'));

  const facts = $derived.by(() => {
    const rows: { label: string; value: string; mono?: boolean; tone?: 'ok' | 'warn' | 'bad' | 'muted' }[] = [];
    const b = billing;
    if (hub.paid) {
      rows.push({ label: 'Plan', value: `${planName(b.plan)}${hasPrice(own) ? ` · ${offerPrice(own)} ${b.plan === 'YEARLY' ? 'a year' : 'a month'}` : ''}` });
      rows.push({
        label: 'Status',
        value: b.state === 'ACTIVE' ? (b.trial ? 'Free trial' : 'Active') : b.state === 'CANCELING' ? (b.trial ? 'Free trial, doesn’t renew' : 'Cancelled, still running') : 'Payment failed',
        // A trial that doesn't renew was usually set up that way (a campaign or a code), not cancelled.
        tone: b.state === 'ACTIVE' || (b.state === 'CANCELING' && b.trial) ? 'ok' : b.state === 'CANCELING' ? 'warn' : 'bad',
      });
      if (b.state === 'ACTIVE' && b.renewsAt) rows.push({ label: b.trial ? 'First payment' : 'Renews', value: dateTime(b.renewsAt), mono: true });
      else if (b.state === 'CANCELING' && b.paidUntil) rows.push({ label: 'Ends', value: dateTime(b.paidUntil), mono: true });
      else if (b.state === 'PAST_DUE' && b.paidUntil) rows.push({ label: 'Paid until', value: dateTime(b.paidUntil), mono: true });
      if (hub.key === 'gifted_paid' && hub.until) rows.push({ label: 'Gifted time until', value: dateTime(hub.until), mono: true });
    } else if (hub.running) {
      rows.push({ label: 'Plan', value: 'Gifted time' });
      rows.push({ label: 'Status', value: 'Active', tone: 'ok' });
      if (hub.until) rows.push({ label: 'Subscribed until', value: dateTime(hub.until), mono: true });
    }
    if (p && p.totalDays > 0) rows.push({ label: 'Total subscribed', value: daysText(p.totalDays) });
    const slots = slotsText(session.me?.setSlots);
    if (slots) rows.push({ label: 'Emote slots', value: slots });
    return rows;
  });

  const note = $derived.by(() => {
    const b = billing;
    if (b.moved && b.state === 'ACTIVE') return `Your subscription has moved. Nothing has been charged; the first payment is ${b.renewsAt ? `on ${date(b.renewsAt)}` : 'at your next renewal'}.`;
    if (hub.key === 'gifted_paid') {
      return b.state === 'CANCELING' && b.paidUntil
        ? `Your paid time ends ${dateTime(b.paidUntil)}. The gift’s days come after it.`
        : b.renewsAt
          ? `Your renewal still bills on ${dateTime(b.renewsAt)}; the gift’s days come after your paid time.`
          : 'The gift’s days come after your paid time.';
    }
    if (b.state === 'CANCELING' && b.trial) return `Nothing is charged: the trial ends ${b.paidUntil ? dateTime(b.paidUntil) : 'at the end of its days'}. Turn on renewal to keep your subscription after it.`;
    if (b.state === 'CANCELING') return `It won’t renew. You keep your subscription until ${b.paidUntil ? dateTime(b.paidUntil) : 'the end of the paid time'}; resume to keep it going.`;
    if (b.state === 'PAST_DUE') return 'The last payment didn’t go through. Update your payment method under Manage billing; it’s tried again automatically.';
    return null;
  });

  // A switch between the plans at the next renewal: offered while the subscription renews on its
  // own plan, with the other plan on offer; not during a free trial, a cancel or a failed payment.
  const other = $derived(billing.plan === 'YEARLY' ? 'MONTHLY' : 'YEARLY');
  const otherOffer = $derived(offerOf(billing, other));
  const switchDate = $derived(billing.nextPlanAt ?? billing.renewsAt);
  const canSwitch = $derived(billing.state === 'ACTIVE' && !!billing.plan && !billing.trial && !billing.moved && !billing.nextPlan && !!otherOffer);
  const switchNote = $derived(
    `${hasPrice(otherOffer) ? `${planName(other)} is ${offerPrice(otherOffer)} ${other === 'YEARLY' ? 'a year' : 'a month'}. ` : ''}It starts at your next renewal${billing.renewsAt ? ` on ${date(billing.renewsAt)}` : ''}. Nothing is charged now.`,
  );

  // Moving to the provider that sells now: what is charged, and when.
  const moveOffer = $derived(offerOf(billing, billing.nextPlan ?? billing.plan ?? 'MONTHLY'));
  const moveNote = $derived(
    `Nothing is charged ${billing.renewsAt ? `until ${date(billing.renewsAt)}` : 'until the time you’ve paid for ends'}.${hasPrice(moveOffer) ? ` After that it’s ${offerPrice(moveOffer)} ${moveOffer.plan === 'YEARLY' ? 'a year' : 'a month'}, plus tax where it applies.` : ''}`,
  );

  // What cancelling does, in the bubble: it runs out instead of stopping now.
  const cancelNote = $derived.by(() => {
    const end = billing.renewsAt ?? billing.paidUntil;
    if (billing.state === 'PAST_DUE') return 'It stops renewing. No more payment attempts.';
    return `You keep it${end ? ` until ${date(end)}` : ' until the paid time ends'}. It won’t renew after that.`;
  });

  const showOffer = $derived(hub.canSubscribe && hub.key !== 'unavailable');
  // The monthly cosmetics without the step's own (the streak badge): the ladder shows those.
  const month = $derived(hub.running && p ? monthCosmetics(p) : []);
  // The second column: this month's cosmetics and the gifts, when there are any.
  const aside = $derived(month.length > 0 || !!sub.gifts?.length || (sub.hubFailed && sub.gifts === null));
  const showLadder = $derived(!!p && p.steps.length > 0 && (hub.running || hub.key === 'lapsed'));
  const offerNote = $derived(hub.key === 'gifted' ? 'Your own subscription starts after the gifted time ends.' : null);
</script>

{#if waiting}
  <p class="strip" role="status">
    <span class="ui-spinner" aria-hidden="true"></span>
    {billing.canMove ? 'Moving your subscription…' : sub.phase === 'slow' ? 'Still waiting for the payment to be confirmed. This can take a minute; it keeps checking.' : 'Confirming your payment…'}
  </p>
{/if}
{#if sub.error}<p class="err" role="alert">{sub.error}</p>{/if}
<CampaignOffer via={campaignVia} ondone={loadHub} />

<div class="cols" class:one={!aside}>
  <div class="col">
    {#if hub.key === 'unavailable'}
      <div class="card flat">
        <State bare title="Payments aren’t available">
          Subscriptions and gifts can’t be bought right now. Check back later.
          {#snippet actions()}<a class="ui-btn secondary" href="/shop">Browse the shop</a>{/snippet}
        </State>
      </div>
    {/if}

    {#if hub.running}
      <div class="card">
        <Section title="Your subscription" id="subscription-h">
          <FactRows items={facts} label="Subscription" />
          {#if note}<p class="note">{note}</p>{/if}
          {#if billing.state === 'ACTIVE' && billing.nextPlan}
            <p class="note">Switches to {planName(billing.nextPlan).toLowerCase()}{switchDate ? ` on ${date(switchDate)}` : ' at your next renewal'}.</p>
          {/if}
          <div class="acts">
            {#if billing.state === 'CANCELING'}
              <button class="ui-btn primary" type="button" disabled={sub.busy} onclick={resume}>{sub.busy ? (billing.trial ? 'Turning on…' : 'Resuming…') : billing.trial ? 'Turn on renewal' : 'Resume subscription'}</button>
            {/if}
            {#if billing.state === 'ACTIVE' && billing.nextPlan}
              <button class="ui-btn secondary" type="button" disabled={sub.busy} onclick={keepPlan}>Keep {planName(billing.plan).toLowerCase()}</button>
            {:else if canSwitch}
              <Confirm tone="plain" wide label="Switch to {other.toLowerCase()}" confirm="Click again: {switchNote}" busy={sub.busy} onconfirm={() => changePlan(other)}>
                {#snippet trigger(props)}<button class="ui-btn secondary" type="button" disabled={sub.busy} {...props}>Switch to {other.toLowerCase()}</button>{/snippet}
              </Confirm>
            {/if}
            {#if hub.paid || billing.canManage}
              <button class="ui-btn secondary" type="button" disabled={sub.busy} onclick={openPortal}>Manage billing<Icon name="arrow-up-right" size={14} /><span class="sr-only"> (opens in a new tab)</span></button>
            {/if}
            {#if billing.state === 'ACTIVE' || billing.state === 'PAST_DUE'}
              <Confirm wide label="Cancel subscription" confirm="Click again: {cancelNote}" busy={sub.busy} onconfirm={cancel} />
            {/if}
          </div>
        </Section>
      </div>
    {/if}

    {#if billing.canMove}
      <div class="card">
        <Section title="Move your subscription" id="move-h">
          <p class="note first">Payments on cyex.tv now go through Stripe. Enter your card there once and your subscription carries on. {moveNote}</p>
          <p class="note first">Your old renewal with Polar stops by itself, and you keep your months and cosmetics.{billing.state === 'CANCELING' ? ' Moving also turns your renewal back on.' : ''}</p>
          <div class="acts move">
            <button class="ui-btn primary" type="button" disabled={busy || sub.busy} onclick={move}>{sub.phase === 'starting' ? 'Opening…' : 'Move my subscription'}</button>
          </div>
        </Section>
      </div>
    {/if}

    {#if hub.key === 'lapsed'}
      <div class="card">
        <Section title="Subscribe" id="subscribe-h">
          <p class="note first">Your subscription has ended{p && p.totalDays > 0 ? `. You were subscribed for ${daysText(p.totalDays)} in total` : ''}.</p>
          {#if showOffer}<PlanOffer offers={billing.offers} {busy} onsubscribe={subscribe} />{/if}
        </Section>
      </div>
    {:else if hub.key === 'none' && showOffer}
      <div class="card">
        <Section title="Subscribe" id="subscribe-h">
          <PlanOffer offers={billing.offers} {busy} onsubscribe={subscribe} />
        </Section>
      </div>
    {/if}

    {#if hub.key === 'gifted' && showOffer}
      <div class="card">
        <Section title="Keep it going" id="subscribe-h">
          <PlanOffer offers={billing.offers} {busy} note={offerNote} onsubscribe={subscribe} />
        </Section>
      </div>
    {/if}
  </div>

  {#if aside}
    <div class="col">
      {#if month.length}
        <div class="card">
          <Section title="Monthly cosmetics" count={month.length} lead="Yours while you’re subscribed.">
            <ul class="cos">
              {#each month as c (`${c.kind}:${c.id}`)}
                <li><HubCosmetic {c} size={24} /></li>
              {/each}
            </ul>
          </Section>
        </div>
      {/if}

      {#if sub.gifts?.length}
        <div class="card">
          <Section title="Gifts you received" count={sub.gifts.length}>
            <ReceivedGifts gifts={sub.gifts} />
            {#if hub.queued.length}<p class="note">Queued gifts start when the time before them ends.</p>{/if}
          </Section>
        </div>
      {:else if sub.hubFailed && sub.gifts === null}
        <RetryNote onretry={loadHub}>Couldn’t load your gifts.</RetryNote>
      {/if}
    </div>
  {/if}
</div>

{#if showLadder && p}
  <div class="card ladder-card">
    <Section title="Month ladder" lead="What your months give you now, and what the next step adds.">
      <LadderProgress progress={p} />
    </Section>
  </div>
{/if}

<style>
  /* Two columns of cards: the plan, and beside it what you hold right now. The columns end level:
     each column's last card grows to the taller one's height. One column when there is nothing for
     the second, and under 900px. The month ladder runs under both, the full width. */
  .cols { display: grid; grid-template-columns: minmax(0, 1.5fr) minmax(0, 1fr); gap: 16px; align-items: stretch; }
  .cols.one { grid-template-columns: minmax(0, 1fr); }
  .col { display: flex; flex-direction: column; gap: 16px; min-width: 0; }
  .col > .card:last-child { flex: 1; }
  .ladder-card { margin-top: 16px; }
  .card { min-width: 0; padding: 0 20px 8px; border: 1px solid var(--border); border-radius: var(--radius-card); background: var(--surface); }
  .card.flat { padding: 24px 20px; }
  @media (max-width: 899.98px) { .cols { grid-template-columns: minmax(0, 1fr); } }
  @media (max-width: 639.98px) { .card { padding: 0 14px 6px; } }
  .strip { display: flex; align-items: center; gap: 10px; margin: 0 0 12px; padding: 10px 12px; border: 1px solid var(--border); border-radius: var(--radius-btn);
    background: var(--surface); font-size: var(--t-small); color: var(--muted); }
  .err { margin: 0 0 12px; font-size: var(--t-small); color: var(--red); }
  .note { margin: 12px 0 0; font-size: var(--t-small); color: var(--muted); }
  .note.first { margin: 0 0 12px; }
  .acts { display: flex; flex-wrap: wrap; gap: 8px; margin-top: 12px; }
  .acts.move { margin: 0 0 8px; }
  .cos { list-style: none; margin: 0; padding: 0; display: grid; }
  .cos li { display: flex; align-items: center; gap: 10px; min-height: 40px; border-top: 1px solid var(--border); font-size: var(--t-ui); }
  .cos li:first-child { border-top: 0; }
</style>
