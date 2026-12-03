<script lang="ts">
  // Gift a subscription: who (RecipientPicker), 1 month or 1 year with the price, "gift
  // anonymously", a summary, then Polar's checkout. Polar's window opens above the page, which a
  // modal would hide, so the dialog steps aside while paying and comes back for the wait ("confirming
  // your payment") and the result. The form keeps what was typed through all of it; closing a dialog
  // that has input asks first. If you close it while the payment is being confirmed, a line on the
  // page keeps saying so and a toast tells you when it arrived.
  import { tick, untrack } from 'svelte';
  import Dialog from '$lib/components/Dialog.svelte';
  import Icon from '$lib/components/Icon.svelte';
  import Segmented from '$lib/components/Segmented.svelte';
  import type { GiftKind, GiftOffer } from '$lib/queries';
  import { gift, resetGift, startGift } from './gift.svelte';
  import { giftDays, giftLength, offerPrice } from './hub';
  import RecipientPicker, { type Picked } from './RecipientPicker.svelte';

  type Props = { offers: GiftOffer[]; meId: string | null };
  let { offers, meId }: Props = $props();

  let dialog = $state<Dialog>();
  let shown = $state(false);
  let hidden = false; // stepped aside for Polar's window: not the person closing it
  let to = $state<Picked | null>(null);
  let kind = $state<GiftKind>('MONTH');
  let anonymous = $state(false);
  let problem = $state<string | null>(null);

  // The sentence about a missing pick goes once someone is picked.
  $effect(() => {
    if (to) problem = null;
  });

  const offer = $derived(offers.find((o) => o.kind === kind) ?? offers[0] ?? null);
  const form = $derived(gift.phase === 'idle' || gift.phase === 'failed');
  const dirty = $derived(form && (!!to || anonymous || kind !== 'MONTH'));
  const days = $derived(giftDays(offer?.kind ?? kind));

  /** Opens the dialog, as the page's Gift button asks (or when the page returns from Polar). */
  export async function open() {
    if (!offers.length) return;
    if (!offers.some((o) => o.kind === kind)) kind = offers[0].kind;
    shown = true;
    await tick();
    dialog?.open();
    if (form) await tick().then(() => dialog?.element().querySelector<HTMLElement>('[role="combobox"], .picked button')?.focus());
  }

  function closed() {
    if (hidden) return;
    shown = false;
    if (gift.phase === 'done' || gift.phase === 'failed') {
      if (gift.phase === 'done') {
        to = null;
        anonymous = false;
        kind = 'MONTH';
      }
      resetGift();
    }
  }

  // Polar's window needs the page: step aside while paying, come back after.
  let wasPaying = false;
  $effect(() => {
    const p = gift.phase;
    untrack(() => {
      if (p === 'paying' && dialog?.isOpen()) {
        hidden = true;
        wasPaying = true;
        dialog.close();
      } else if (wasPaying && p !== 'paying' && p !== 'starting') {
        wasPaying = false;
        hidden = false;
        shown = true;
        void tick().then(() => dialog?.open());
      }
    });
  });

  async function submit(e: SubmitEvent) {
    e.preventDefault();
    problem = null;
    if (!to) {
      problem = 'Pick who gets the gift.';
      await tick();
      dialog?.element().querySelector<HTMLElement>('[role="combobox"]')?.focus();
      return;
    }
    if (to.id === meId) {
      problem = 'You can’t gift yourself. Pick someone else.';
      return;
    }
    await startGift({ id: to.id, displayName: to.displayName }, kind, anonymous);
  }

  async function again() {
    resetGift();
    await tick();
    dialog?.element().querySelector<HTMLElement>('[role="combobox"], .picked button')?.focus();
  }

  const busy = $derived(gift.phase === 'starting' || gift.phase === 'paying');
  const name = $derived(gift.to?.displayName ?? to?.displayName ?? 'They');
</script>

<Dialog bind:this={dialog} title="Gift a subscription" guard={dirty} {busy} onsubmit={submit} onclose={closed} describedby="gift-sub">
  <p class="ui-hint" id="gift-sub">One payment, no renewal. It adds time to their subscription.</p>
  {#if gift.phase === 'done'}
    <div class="done" role="status">
      <Icon name="check" size={20} stroke={2.4} />
      <p class="big"><bdi>{gift.to?.displayName ?? 'They'}</bdi> {gift.to ? 'gets' : 'get'} {giftDays(gift.paid?.kind ?? gift.kind)} days.</p>
      <p class="ui-hint">It shows on their subscription page{gift.paid?.anonymous ? ', without your name' : ', with your name'}.</p>
    </div>
  {:else if gift.phase === 'confirming' || gift.phase === 'slow'}
    <div class="wait" role="status">
      <span class="ui-spinner" aria-hidden="true"></span>
      <p class="big">{gift.phase === 'slow' ? 'Still waiting for the payment to be confirmed' : 'Confirming your payment…'}</p>
      <p class="ui-hint">
        {#if gift.phase === 'slow'}This can take a minute; it keeps checking.{:else}This takes a few seconds.{/if}
        You can close this: the gift arrives once the payment is confirmed, and you get a message.
      </p>
    </div>
  {:else if gift.phase === 'starting' || gift.phase === 'paying'}
    <div class="wait" role="status">
      <span class="ui-spinner" aria-hidden="true"></span>
      <p class="big">{gift.phase === 'starting' ? 'Opening the payment…' : 'Complete the payment in the Polar window'}</p>
    </div>
  {:else}
    <RecipientPicker bind:value={to} {meId} error={problem} />
    <div class="field">
      <span class="ui-label" id="gift-len">Length</span>
      {#if offers.length > 1}
        <Segmented label="Length" options={offers.map((o) => ({ value: o.kind, label: `${giftLength(o.kind)} · ${offerPrice(o)}` }))} value={kind} onchange={(v) => (kind = v)} />
      {:else if offer}
        <p class="one" aria-labelledby="gift-len">{giftLength(offer.kind)} · {offerPrice(offer)}</p>
      {/if}
      {#if offer?.kind === 'YEAR'}<p class="ui-hint">A year counts as 12 gifts toward event goals.</p>{/if}
    </div>
    <label class="ui-check anon">
      <input type="checkbox" bind:checked={anonymous} aria-describedby="gift-anon" />
      <span>Gift anonymously</span>
    </label>
    <p class="ui-hint tight" id="gift-anon">They won’t see your name. Staff can.</p>
    {#if offer}
      <p class="summary">
        {#if to}<bdi>{to.displayName}</bdi> gets {days} days{:else}They get {days} days{/if} for {offerPrice(offer)}. {anonymous ? 'They’ll see an anonymous gift.' : 'They’ll see it’s from you.'}
      </p>
    {/if}
    {#if gift.error}<p class="ui-error" role="alert">{gift.error}</p>{/if}
  {/if}
  {#snippet footer()}
    {#if gift.phase === 'done'}
      <button class="ui-btn primary" type="button" onclick={() => dialog?.close()}>Done</button>
    {:else if gift.phase === 'confirming' || gift.phase === 'slow'}
      <button class="ui-btn secondary" type="button" onclick={() => dialog?.close()}>Close</button>
    {:else if busy}
      <button class="ui-btn secondary" type="button" disabled>Cancel</button>
    {:else}
      <button class="ui-btn secondary" type="button" onclick={() => dialog?.close()}>Cancel</button>
      {#if gift.phase === 'failed'}
        <button class="ui-btn primary" type="button" onclick={again}>Start again</button>
      {:else}
        <button class="ui-btn primary" type="submit" disabled={!offer}>Continue to payment</button>
      {/if}
    {/if}
  {/snippet}
</Dialog>

{#if !shown && (gift.phase === 'confirming' || gift.phase === 'slow')}
  <p class="strip" role="status">
    <span class="ui-spinner" aria-hidden="true"></span>
    {gift.phase === 'slow' ? 'Still confirming the gift payment. This can take a minute.' : 'Confirming the gift payment…'}
    <button class="link" type="button" onclick={open}>Details</button>
  </p>
{/if}

<style>
  .field { display: grid; gap: 6px; min-width: 0; }
  .one { margin: 0; font-size: var(--t-ui); font-weight: 600; }
  .anon { min-height: 32px; font-size: var(--t-ui); }
  .tight { margin: -8px 0 0 23px; }
  .summary { margin: 0; padding: 10px 12px; border: 1px solid var(--border); border-radius: var(--radius-btn); background: var(--surface); font-size: var(--t-small); color: var(--text); overflow-wrap: anywhere; }
  .wait, .done { display: grid; justify-items: center; gap: 8px; padding: 16px 8px; text-align: center; }
  .done :global(svg) { color: var(--green); }
  .big { margin: 0; font-size: var(--t-ui); font-weight: 600; overflow-wrap: anywhere; }
  .wait .ui-hint, .done .ui-hint { margin: 0; max-width: 40ch; }
  .strip { display: flex; align-items: center; gap: 10px; margin: 0 0 12px; padding: 10px 12px; border: 1px solid var(--border); border-radius: var(--radius-btn);
    background: var(--surface); font-size: var(--t-small); color: var(--muted); }
  .link { padding: 0; border: 0; background: none; color: var(--text); font: inherit; font-weight: 500; text-decoration: underline; text-underline-offset: 3px; cursor: pointer; }
  .link:focus-visible { outline: 2px solid var(--focus-ring); outline-offset: 2px; border-radius: var(--radius-sm); }
</style>
