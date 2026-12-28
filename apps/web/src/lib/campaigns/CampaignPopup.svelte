<script lang="ts">
  // The campaign pop-up (ADR 0056, 0081), built by the root layout for signed-in pages. Two kinds:
  //
  // - The thank-you: an import just gave a campaign's days (noteImport queued it). It opens once
  //   per gift, even when an offer already showed in this page load, and closing it changes nothing.
  // - The offer: days an import made before the campaign started opened, or a Polar trial (it
  //   needs a card, so it always waits for a claim). It opens at most once per page load, for an
  //   offer that wasn't put away. "Not now" (any close without claiming) puts it away for that
  //   campaign on the server; the subscription page keeps it. Claiming days adds them at once and
  //   the pop-up turns into the thank-you. Claiming a trial closes the pop-up before Polar's
  //   window opens (the page behind a dialog is inert); Polar's success goes to the subscription
  //   page, which waits for the trial; closing Polar's window leaves a note that it is waiting.
  //
  // Never on staff or sign-in pages or the subscription page, and never over another pop-up: it
  // waits until that one closes.
  import { onMount, tick } from 'svelte';
  import { goto } from '$app/navigation';
  import Dialog from '$lib/components/Dialog.svelte';
  import Icon from '$lib/components/Icon.svelte';
  import { notify } from '$lib/tool/notices.svelte';
  import { session } from '$lib/tool/session.svelte';
  import { campaigns, claimOffer, clearClaimError, dismissOffer, loadOffers, thanked } from './campaigns.svelte';
  import GiftArt from './GiftArt.svelte';
  import { copyOf, giftCopy, isMove, popupAllowedOn, popupOffer, shouldShow, type Offer } from './offer';

  let { path = '/' }: { path?: string } = $props();

  let dlg = $state<Dialog>();
  /** The offer on screen: kept while it shows, so a fresh read doesn't swap it under the reader. */
  let offer = $state<Offer | null>(null);
  /** It shows as the thank-you (the days are given). */
  let gift = $state(false);
  /** Closed to open a trial's checkout: not put away. */
  let leaving = false;

  const signedIn = $derived(!!session.me && !session.ended);
  const thanks = $derived(campaigns.given[0] ?? null);
  const candidate = $derived(popupOffer(campaigns.offers));
  const copy = $derived(offer ? (gift ? giftCopy(offer) : copyOf(offer)) : null);
  const busy = $derived(campaigns.phase === 'starting');
  const error = $derived(offer && !gift && campaigns.claiming === offer.campaignId ? campaigns.error : null);

  onMount(() => {
    if (signedIn) void loadOffers();
  });

  const anyOpen = () => !!document.querySelector('dialog[open]');

  /** Waits until no other dialog is open, then opens with `o`. */
  function openWhenFree(o: Offer, asGift: boolean) {
    let stale = false;
    let settle: ReturnType<typeof setTimeout> | undefined;
    const tryOpen = () => {
      if (stale || anyOpen()) return;
      if (asGift) thanked(o.campaignId);
      else if (campaigns.shown) return;
      campaigns.shown = true;
      offer = o;
      gift = asGift;
      leaving = false;
      clearClaimError();
      void tick().then(() => dlg?.open());
    };
    // Another dialog closing: give its exit a moment, then look again.
    const watch = new MutationObserver(() => {
      clearTimeout(settle);
      if (!anyOpen()) settle = setTimeout(tryOpen, 450);
    });
    watch.observe(document.body, { subtree: true, attributes: true, attributeFilter: ['open'] });
    void tick().then(tryOpen);
    return () => {
      stale = true;
      clearTimeout(settle);
      watch.disconnect();
    };
  }

  // The thank-you first: it opens whenever there is one and the page allows it.
  $effect(() => {
    if (!thanks || !signedIn || campaigns.phase !== 'idle' || !popupAllowedOn(path)) return;
    return openWhenFree(thanks, true);
  });

  // Then an offer, once per page load.
  $effect(() => {
    if (thanks || !shouldShow({ offer: candidate, path, shown: campaigns.shown, busy: campaigns.phase !== 'idle', signedIn })) return;
    return openWhenFree(candidate!, false);
  });

  function act() {
    if (!offer || busy) return;
    if (gift) {
      dlg?.close();
      void goto('/me/subscription');
      return;
    }
    const o = offer;
    void claimOffer(o.campaignId, {
      beforeOpen: () => {
        leaving = true;
        dlg?.close();
      },
      onpaid: (checkout) => void goto(`/me/subscription?campaign=${encodeURIComponent(checkout)}`),
      onclosed: () =>
        notify(isMove(o) ? 'Nothing was charged. You can finish moving from your subscription page.' : `Your ${o.trialDays}-day trial is waiting. Finish claiming it from your subscription page.`, false, {
          action: { label: 'Open', href: () => '/me/subscription' },
        }),
      ondone: () => {
        // The days are given: the same pop-up says thank you.
        offer = campaigns.offers?.find((x) => x.campaignId === o.campaignId) ?? o;
        gift = true;
      },
    });
  }

  function closed() {
    // An offer closed without claiming is put away for this campaign; a thank-you, or a close to
    // open a trial's checkout, just closes.
    if (offer && !gift && !leaving) dismissOffer(offer.campaignId);
  }
</script>

<Dialog bind:this={dlg} bare class="campaign-dlg" titleId="campaign-title" describedby="campaign-text" {busy} onclose={closed}>
  {#if offer && copy}
    <div class="grid">
      <div class="stage"><GiftArt kind={isMove(offer) ? 'move' : 'gift'} /></div>
      <div class="copy">
        <p class="kicker">{copy.kicker}</p>
        <h2 class="ui-dialog-title big" id="campaign-title"><bdi>{copy.heading}</bdi></h2>
        <p class="text" id="campaign-text">{copy.text}</p>
        <ul class="facts" aria-label={gift ? 'About your gift' : 'About this offer'}>
          {#each copy.facts as f (f.text)}
            <li><Icon name={f.icon} size={15} />{f.text}</li>
          {/each}
        </ul>
        <p class="fine">{copy.fine}</p>
        {#if error}<p class="err" role="alert">{error}</p>{/if}
      </div>
    </div>
    <footer>
      <button class="ui-btn ghost" type="button" disabled={busy} onclick={() => dlg?.close()}>{gift ? 'Close' : 'Not now'}</button>
      <button class="ui-btn primary" type="button" disabled={busy} aria-busy={busy} onclick={act}>
        {#if busy}<span class="ui-spinner" aria-hidden="true"></span>{copy.busyAction}{:else}{copy.action}{/if}
      </button>
    </footer>
  {/if}
</Dialog>

<style>
  :global(.ui-dialog.campaign-dlg) { width: min(760px, calc(100vw - 24px)); }
  .grid { display: grid; grid-template-columns: minmax(0, 300px) minmax(0, 1fr); }
  .stage { min-height: 320px; background: var(--bg); border-right: 1px solid var(--border); }
  .copy { display: grid; align-content: center; justify-items: start; gap: 10px; padding: 28px 24px 24px; min-width: 0; }
  p { margin: 0; }
  .kicker { font-size: var(--t-label); font-weight: 700; letter-spacing: .06em; text-transform: uppercase; color: var(--dim); }
  .big { font-size: clamp(22px, 2.4vw, 28px); line-height: 1.15; letter-spacing: -.02em; }
  .text { font-size: var(--t-ui); line-height: 1.5; color: var(--muted); max-width: 46ch; }
  .facts { list-style: none; margin: 6px 0 0; padding: 0; display: grid; gap: 6px; }
  .facts li { display: flex; align-items: center; gap: 8px; font-size: var(--t-small); font-weight: 600; }
  .facts li :global(svg) { flex: none; color: var(--dim); }
  .fine { font-size: var(--t-fine); line-height: 1.45; color: var(--dim); }
  .err { font-size: var(--t-small); color: var(--red); }
  @media (max-width: 639.98px) {
    .grid { grid-template-columns: minmax(0, 1fr); }
    .stage { min-height: 0; height: 180px; border-right: 0; border-bottom: 1px solid var(--border); }
    .copy { padding: 18px 16px 16px; }
  }
  /* A short phone: a smaller picture, and the buttons side by side, so the text gets the room (the dialog scrolls, its footer stays in view). */
  @media (max-width: 639.98px) and (max-height: 640px) {
    .stage { height: 96px; }
    .copy { padding: 14px 16px 12px; gap: 8px; }
    footer { flex-wrap: nowrap; }
    footer :global(.ui-btn) { flex: 1 1 0; min-width: 0; }
  }
</style>
