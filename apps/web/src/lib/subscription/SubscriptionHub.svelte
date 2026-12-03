<script lang="ts">
  // The subscription page's content, for every state of hub.ts: the plan and what you can do with
  // it (cancel, resume, manage billing), this month's cosmetics, the month ladder, the gifts you
  // were given, and, without a paid subscription, the offer. It reads and changes the store in
  // lib/shop/subscription.svelte.ts; paying happens in Polar's window and is confirmed by asking.
  import FactRows from '$lib/components/FactRows.svelte';
  import Icon from '$lib/components/Icon.svelte';
  import RetryNote from '$lib/components/RetryNote.svelte';
  import Section from '$lib/components/Section.svelte';
  import State from '$lib/components/State.svelte';
  import BadgeIcon from '$lib/cosmetics/BadgeIcon.svelte';
  import PaintedName from '$lib/cosmetics/PaintedName.svelte';
  import { clean, dateTime } from '$lib/format';
  import Confirm from '$lib/tool/Confirm.svelte';
  import { cancel, loadHub, openPortal, resume, subscribe, subscription as sub } from '$lib/shop/subscription.svelte';
  import type { HubBilling } from '$lib/queries';
  import { daysText, hubOf, offerOf, offerPrice, planName } from './hub';
  import LadderProgress from './LadderProgress.svelte';
  import PlanOffer from './PlanOffer.svelte';
  import ReceivedGifts from './ReceivedGifts.svelte';

  let { billing }: { billing: HubBilling } = $props();

  const hub = $derived(hubOf(billing, sub.progress, sub.gifts ?? []));
  const p = $derived(sub.progress);
  const waiting = $derived(sub.phase === 'confirming' || sub.phase === 'slow');
  const busy = $derived(sub.phase !== 'idle');
  const own = $derived(offerOf(billing, billing.plan ?? 'MONTHLY'));

  const facts = $derived.by(() => {
    const rows: { label: string; value: string; mono?: boolean; tone?: 'ok' | 'warn' | 'bad' | 'muted' }[] = [];
    const b = billing;
    if (hub.paid) {
      rows.push({ label: 'Plan', value: `${planName(b.plan)}${own && own.priceCents > 0 ? ` · ${offerPrice(own)} ${b.plan === 'YEARLY' ? 'a year' : 'a month'}` : ''}` });
      rows.push({
        label: 'Status',
        value: b.state === 'ACTIVE' ? 'Active' : b.state === 'CANCELING' ? 'Cancelled, still running' : 'Payment failed',
        tone: b.state === 'ACTIVE' ? 'ok' : b.state === 'CANCELING' ? 'warn' : 'bad',
      });
      if (b.state === 'ACTIVE' && b.renewsAt) rows.push({ label: 'Renews', value: dateTime(b.renewsAt), mono: true });
      else if (b.state === 'CANCELING' && b.paidUntil) rows.push({ label: 'Ends', value: dateTime(b.paidUntil), mono: true });
      else if (b.state === 'PAST_DUE' && b.paidUntil) rows.push({ label: 'Paid until', value: dateTime(b.paidUntil), mono: true });
      if (hub.key === 'gifted_paid' && hub.until) rows.push({ label: 'Gifted time until', value: dateTime(hub.until), mono: true });
    } else if (hub.running) {
      rows.push({ label: 'Plan', value: 'Gifted time' });
      rows.push({ label: 'Status', value: 'Active', tone: 'ok' });
      if (hub.until) rows.push({ label: 'Subscribed until', value: dateTime(hub.until), mono: true });
    }
    if (p && p.totalDays > 0) rows.push({ label: 'Total subscribed', value: daysText(p.totalDays) });
    return rows;
  });

  const note = $derived.by(() => {
    const b = billing;
    if (hub.key === 'gifted_paid') {
      return b.state === 'CANCELING' && b.paidUntil
        ? `Your paid time ends ${dateTime(b.paidUntil)}. The gift’s days come after it.`
        : b.renewsAt
          ? `Your renewal still bills on ${dateTime(b.renewsAt)}; the gift’s days come after your paid time.`
          : 'The gift’s days come after your paid time.';
    }
    if (b.state === 'CANCELING') return `It won’t renew. You keep your subscription until ${b.paidUntil ? dateTime(b.paidUntil) : 'the end of the paid time'}; resume to keep it going.`;
    if (b.state === 'PAST_DUE') return 'The last payment didn’t go through. Update your payment method under Manage billing; Polar tries again.';
    return null;
  });

  const showOffer = $derived(hub.canSubscribe && hub.key !== 'unavailable');
  const offerNote = $derived(hub.key === 'gifted' ? 'Your own subscription starts after the gifted time ends.' : null);
</script>

{#if waiting}
  <p class="strip" role="status">
    <span class="ui-spinner" aria-hidden="true"></span>
    {sub.phase === 'slow' ? 'Still waiting for the payment to be confirmed. This can take a minute; it keeps checking.' : 'Confirming your payment…'}
  </p>
{/if}
{#if sub.error}<p class="err" role="alert">{sub.error}</p>{/if}

{#if hub.key === 'unavailable'}
  <State bare title="Subscriptions aren’t available right now">
    There is nothing to subscribe to at the moment. Check back later.
    {#snippet actions()}<a class="ui-btn secondary" href="/shop">Browse the shop</a>{/snippet}
  </State>
{/if}

{#if hub.running}
  <Section title="Your subscription" id="subscription-h">
    <FactRows items={facts} label="Subscription" />
    {#if note}<p class="note">{note}</p>{/if}
    <div class="acts">
      {#if billing.state === 'CANCELING'}
        <button class="ui-btn primary" type="button" disabled={sub.busy} onclick={resume}>{sub.busy ? 'Resuming…' : 'Resume subscription'}</button>
      {/if}
      {#if billing.state === 'ACTIVE' || billing.state === 'PAST_DUE'}
        <Confirm label="Cancel subscription" confirm="Click again to cancel" busy={sub.busy} onconfirm={cancel} />
      {/if}
      {#if hub.paid || billing.canManage}
        <button class="ui-btn secondary" type="button" disabled={sub.busy} onclick={openPortal}>Manage billing<Icon name="arrow-up-right" size={14} /><span class="sr-only"> (opens in a new tab)</span></button>
      {/if}
    </div>
  </Section>
{/if}

{#if hub.key === 'lapsed'}
  <Section title="Subscribe" id="subscribe-h">
    <p class="note first">Your subscription has ended{p && p.totalDays > 0 ? `. You were subscribed for ${daysText(p.totalDays)} in total` : ''}.</p>
    {#if showOffer}<PlanOffer offers={billing.offers} {busy} onsubscribe={subscribe} />{/if}
  </Section>
{:else if hub.key === 'none' && showOffer}
  <Section title="Subscribe" id="subscribe-h">
    <PlanOffer offers={billing.offers} {busy} onsubscribe={subscribe} />
  </Section>
{/if}

{#if hub.running && p?.currentCosmetics.length}
  <Section title="This month’s cosmetics" count={p.currentCosmetics.length} lead="Yours while you’re subscribed.">
    <ul class="cos">
      {#each p.currentCosmetics as c (`${c.kind}:${c.id}`)}
        <li>
          {#if c.kind === 'BADGE' && c.badge}
            <BadgeIcon badge={c.badge} size={24} /><span class="nm"><bdi>{clean(c.name)}</bdi></span><span class="kind">Badge</span>
          {:else if c.paint}
            <span class="sw" aria-hidden="true"><Icon name="brush" size={16} /></span><span class="nm"><PaintedName name={c.name} paint={c.paint} /></span><span class="kind">Paint</span>
          {:else}
            <span class="nm"><bdi>{clean(c.name)}</bdi></span><span class="kind">{c.kind === 'BADGE' ? 'Badge' : 'Paint'}</span>
          {/if}
        </li>
      {/each}
    </ul>
  </Section>
{/if}

{#if p && p.steps.length && (hub.running || hub.key === 'lapsed')}
  <Section title="Month ladder" lead="Stay subscribed and more unlocks.">
    <LadderProgress progress={p} />
  </Section>
{/if}

{#if sub.gifts?.length}
  <Section title="Gifts you received" count={sub.gifts.length}>
    <ReceivedGifts gifts={sub.gifts} />
    {#if hub.queued.length}<p class="note">Queued gifts start when the time before them ends.</p>{/if}
  </Section>
{:else if sub.hubFailed && sub.gifts === null}
  <RetryNote onretry={loadHub}>Couldn’t load your gifts.</RetryNote>
{/if}

{#if hub.key === 'gifted' && showOffer}
  <Section title="Keep it going" id="subscribe-h">
    <PlanOffer offers={billing.offers} {busy} note={offerNote} onsubscribe={subscribe} />
  </Section>
{/if}

<style>
  .strip { display: flex; align-items: center; gap: 10px; margin: 0 0 12px; padding: 10px 12px; border: 1px solid var(--border); border-radius: var(--radius-btn);
    background: var(--surface); font-size: var(--t-small); color: var(--muted); }
  .err { margin: 0 0 12px; font-size: var(--t-small); color: var(--red); }
  .note { margin: 12px 0 0; font-size: var(--t-small); color: var(--muted); }
  .note.first { margin: 0 0 12px; }
  .acts { display: flex; flex-wrap: wrap; gap: 8px; margin-top: 12px; }
  .cos { list-style: none; margin: 0; padding: 0; display: grid; }
  .cos li { display: flex; align-items: center; gap: 10px; min-height: 40px; border-top: 1px solid var(--border); font-size: var(--t-ui); }
  .cos li:first-child { border-top: 0; }
  .sw { flex: none; display: inline-grid; place-items: center; width: 24px; height: 24px; color: var(--muted); }
  .nm { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-weight: 600; }
  .kind { flex: none; font-size: var(--t-fine); color: var(--muted); }
</style>
