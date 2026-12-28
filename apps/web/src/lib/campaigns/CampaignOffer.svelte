<script lang="ts">
  // The campaign offers on the subscription page (ADR 0056, 0081), each one that can still be
  // taken, also after the pop-up was put away: this is where it stays reachable. Days are added at
  // once; a Polar trial (ELIGIBLE, or PENDING: "Finish claiming your 30-day trial") opens Polar's
  // window over the page and then waits here for the trial ("Starting your trial…"). A claimed
  // offer shows nothing more (the subscription block shows the time); one the account can't take
  // shows nothing, or its reason when the person came back from Polar (`via`).
  import Icon from '$lib/components/Icon.svelte';
  import { campaigns, claimOffer } from './campaigns.svelte';
  import GiftArt from './GiftArt.svelte';
  import { copyOf, isMove, pageOffers } from './offer';

  // `after`: what a subscription that moves costs once the free time is over.
  let { via = false, after = '', ondone }: { via?: boolean; after?: string; ondone?: () => void } = $props();

  const offers = $derived(pageOffers(campaigns.offers));
  const waiting = $derived(campaigns.phase === 'confirming' || campaigns.phase === 'slow');
  const busy = $derived(campaigns.phase === 'starting' || campaigns.phase === 'paying');
  const refused = $derived(via && !offers.length && !waiting ? (campaigns.offers?.find((o) => o.state === 'NOT_ELIGIBLE') ?? null) : null);

  const claim = (id: string) => void claimOffer(id, { ondone });
  /** The offer the error is about: the one being claimed, else the first. */
  const failed = $derived(campaigns.error ? (offers.find((o) => o.campaignId === campaigns.claiming) ?? offers[0])?.campaignId : null);
</script>

{#if waiting}
  <p class="strip" role="status">
    <span class="ui-spinner" aria-hidden="true"></span>
    {campaigns.phase === 'slow'
      ? 'Checkout complete. We’re checking your trial status. This can take a minute.'
      : 'Starting your trial…'}
  </p>
{/if}

{#if offers.length && !waiting}
  {#each offers as offer (offer.campaignId)}
    {@const copy = copyOf(offer)}
    {@const starting = campaigns.phase === 'starting' && campaigns.claiming === offer.campaignId}
    <section class="offer" aria-labelledby="campaign-offer-{offer.campaignId}">
      <div class="stage"><GiftArt compact kind={isMove(offer) ? 'move' : 'gift'} /></div>
      <div class="copy">
        <p class="kicker">{copy.kicker}</p>
        <h2 class="title" id="campaign-offer-{offer.campaignId}"><bdi>{copy.heading}</bdi></h2>
        <p class="text">{copy.text}</p>
        <ul class="facts" aria-label="About this offer">
          {#each copy.facts as f (f.text)}<li><Icon name={f.icon} size={14} />{f.text}</li>{/each}
        </ul>
        <p class="fine">{copy.fine}{offer.moves && after ? ` ${after}` : ''}</p>
        {#if failed === offer.campaignId}<p class="err" role="alert">{campaigns.error}</p>{/if}
        <div class="acts">
          <button class="ui-btn primary" type="button" disabled={busy} aria-busy={starting} onclick={() => claim(offer.campaignId)}>
            {#if starting}<span class="ui-spinner" aria-hidden="true"></span>{copy.busyAction}{:else}{copy.action}{/if}
          </button>
        </div>
      </div>
    </section>
  {/each}
{:else if campaigns.error}
  <p class="err alone" role="alert">{campaigns.error}</p>
{:else if refused}
  <p class="strip" role="status"><Icon name="gift" size={15} />{refused.reason ?? 'This offer isn’t available for your account.'}</p>
{/if}

<style>
  p { margin: 0; }
  .strip { display: flex; align-items: center; gap: 10px; margin: 0 0 12px; padding: 10px 12px; border: 1px solid var(--border); border-radius: var(--radius-btn);
    background: var(--surface); font-size: var(--t-small); color: var(--muted); }
  .strip :global(svg) { flex: none; color: var(--dim); }
  .offer { display: grid; grid-template-columns: minmax(180px, 260px) minmax(0, 1fr); margin: 0 0 16px; border: 1px solid var(--border); border-radius: var(--radius-card);
    background: var(--surface); overflow: hidden; }
  .stage { min-height: 220px; background: var(--bg); border-right: 1px solid var(--border); }
  .copy { display: grid; align-content: center; justify-items: start; gap: 8px; padding: 22px 24px; min-width: 0; }
  .kicker { font-size: var(--t-label); font-weight: 700; letter-spacing: .06em; text-transform: uppercase; color: var(--dim); }
  .title { margin: 0; font-size: clamp(20px, 2vw, 24px); font-weight: 600; line-height: 1.2; letter-spacing: -.015em; overflow-wrap: anywhere; }
  .text { max-width: 60ch; font-size: var(--t-ui); line-height: 1.5; color: var(--muted); }
  .facts { list-style: none; margin: 4px 0 0; padding: 0; display: flex; flex-wrap: wrap; gap: 6px 18px; }
  .facts li { display: inline-flex; align-items: center; gap: 6px; font-size: var(--t-small); font-weight: 600; }
  .facts li :global(svg) { flex: none; color: var(--dim); }
  .fine { font-size: var(--t-fine); line-height: 1.45; color: var(--dim); }
  .err { font-size: var(--t-small); color: var(--red); }
  .err.alone { margin: 0 0 12px; }
  .acts { display: flex; flex-wrap: wrap; gap: 8px; margin-top: 6px; }
  @media (max-width: 719.98px) {
    .offer { grid-template-columns: minmax(0, 1fr); }
    .stage { min-height: 0; height: 160px; border-right: 0; border-bottom: 1px solid var(--border); }
    .copy { padding: 16px 14px; }
  }
</style>
