<script lang="ts">
  // The campaign pop-up (ADR 0056): a free trial for accounts that did what a campaign rewards
  // (imported their emotes). Built by the root layout for signed-in pages; it reads the offers
  // once per page load, and again when an import brings emotes in (noteImport). It opens at most
  // once per page load, for an offer that can be claimed (ELIGIBLE, or PENDING: "Finish claiming")
  // and wasn't put away, never on staff or sign-in pages or the subscription page (the offer is
  // there already), and never over another pop-up: it waits until that one closes.
  //
  // "Not now" (and any other close without claiming) puts it away for that campaign on the server;
  // the subscription page keeps the offer. Claiming closes it before Polar's window opens (the page
  // behind a dialog is inert); Polar's success goes to the subscription page, which waits for the
  // trial; closing Polar's window leaves a note that the trial is waiting.
  import { onMount, tick } from 'svelte';
  import { goto } from '$app/navigation';
  import Dialog from '$lib/components/Dialog.svelte';
  import Icon from '$lib/components/Icon.svelte';
  import { notify } from '$lib/tool/notices.svelte';
  import { session } from '$lib/tool/session.svelte';
  import { campaigns, claimOffer, clearClaimError, dismissOffer, loadOffers } from './campaigns.svelte';
  import GiftArt from './GiftArt.svelte';
  import { copyOf, popupOffer, shouldShow, type Offer } from './offer';

  let { path = '/' }: { path?: string } = $props();

  let dlg = $state<Dialog>();
  /** The offer on screen: kept while it shows, so a fresh read doesn't swap it under the reader. */
  let offer = $state<Offer | null>(null);
  let claimed = false;

  const signedIn = $derived(!!session.me && !session.ended);
  const candidate = $derived(popupOffer(campaigns.offers));
  const copy = $derived(offer ? copyOf(offer) : null);
  const busy = $derived(campaigns.phase === 'starting');
  const error = $derived(offer && campaigns.claiming === offer.campaignId ? campaigns.error : null);

  onMount(() => {
    if (signedIn) void loadOffers();
  });

  const anyOpen = () => !!document.querySelector('dialog[open]');

  // Opens when everything allows it; while another pop-up is open it waits for that one to close.
  $effect(() => {
    if (!shouldShow({ offer: candidate, path, shown: campaigns.shown, busy: campaigns.phase !== 'idle', signedIn })) return;
    const o = candidate!;
    let stale = false;
    let settle: ReturnType<typeof setTimeout> | undefined;
    const tryOpen = () => {
      if (stale || campaigns.shown) return;
      if (anyOpen()) return;
      campaigns.shown = true;
      offer = o;
      claimed = false;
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
  });

  function claim() {
    if (!offer || busy) return;
    const o = offer;
    void claimOffer(o.campaignId, {
      beforeOpen: () => {
        claimed = true;
        dlg?.close();
      },
      onpaid: (checkout) => void goto(`/me/subscription?campaign=${encodeURIComponent(checkout)}`),
      onclosed: () =>
        notify(`Your ${o.trialDays}-day trial is waiting. Finish claiming it from your subscription page.`, false, {
          action: { label: 'Open', href: () => '/me/subscription' },
        }),
    });
  }

  function closed() {
    // Put away for this campaign, unless it was closed to open the checkout.
    if (offer && !claimed) dismissOffer(offer.campaignId);
  }
</script>

<Dialog bind:this={dlg} bare class="campaign-dlg" titleId="campaign-title" describedby="campaign-text" {busy} onclose={closed}>
  {#if offer && copy}
    <div class="grid">
      <div class="stage"><GiftArt /></div>
      <div class="copy">
        <p class="kicker">{copy.kicker}</p>
        <h2 class="ui-dialog-title big" id="campaign-title"><bdi>{copy.heading}</bdi></h2>
        <p class="text" id="campaign-text">{copy.text}</p>
        <ul class="facts" aria-label="About this offer">
          {#each copy.facts as f (f.text)}
            <li><Icon name={f.icon} size={15} />{f.text}</li>
          {/each}
        </ul>
        <p class="fine">{copy.fine}</p>
        {#if error}<p class="err" role="alert">{error}</p>{/if}
      </div>
    </div>
    <footer>
      <button class="ui-btn ghost" type="button" disabled={busy} onclick={() => dlg?.close()}>Not now</button>
      <button class="ui-btn primary" type="button" disabled={busy} aria-busy={busy} onclick={claim}>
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
