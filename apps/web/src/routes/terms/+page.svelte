<script lang="ts">
  // /terms: Terms of service for cyex.tv, using the shared cyex docs layout (like /guidelines and
  // /help). Written in plain, concrete language matched to how cyex.tv actually works (Twitch/Kick
  // OAuth, two-stage emote review, Stripe (Link) and, for older subscriptions, Polar as Merchant of Record, AGPL-3.0 code, takedowns).
  import '$lib/docs/docs.css';
  import { onMount } from 'svelte';
  import { initDocs } from '$lib/docs/behaviour';
  import Prose from '$lib/docs/Prose.svelte';
  import { paragraphs, type Segment } from '$lib/docs/example';
  import RailLayout from '$lib/shell/RailLayout.svelte';

  const EFFECTIVE = '2026/12/31';

  type Section = { id: string; title: string; paras: Segment[][] };
  const sec = (id: string, title: string, body: string): Section => ({ id, title, paras: paragraphs(body) });

  const SECTIONS: Section[] = [
    sec(
      'using-cyex-tv',
      'Using cyex.tv',
      `These terms govern your use of the cyex.tv website, public and authenticated APIs, browser extension, and related services (together, “cyex.tv”). By accessing or using cyex.tv, you agree to these terms and our [Emote guidelines](/guidelines).

cyex.tv is an independent service and is not affiliated with, endorsed by, or sponsored by Twitch, Kick or Discord. You must also comply with Twitch’s and Kick’s own terms whenever you use cyex.tv alongside their platforms.

You must be at least 13 years old, or older if your country requires it, to have an account. To buy something you must be of legal age where you live, or a parent or guardian must make the purchase. The cyex.tv source code is open source under AGPL-3.0, which governs reuse of the code; these terms govern your use of the hosted cyex.tv service.`,
    ),
    sec(
      'accounts',
      'Accounts and editors',
      `You sign in to cyex.tv with Twitch, Kick or Discord; we never see your password there. You’re responsible for keeping your linked platform accounts, browser sessions, console tokens, and developer API keys secure, and for activity carried out through them.

If you add account editors to help manage your sets, channels, or equipped cosmetics, you’re responsible for the actions they take within the permissions you grant. You can change or revoke editor permissions at any time under [Editors](/me/settings/editors).

Creating or linking new accounts to bypass a restriction or account block isn’t allowed.`,
    ),
    sec(
      'content',
      'Emotes, pictures and offline screens',
      `You keep whatever ownership rights you hold in the emotes, titles, tags, profile pictures, and offline screens you upload. You confirm that you created the work or have permission to upload and share it on cyex.tv, and that it follows our [Emote guidelines](/guidelines).

By uploading to cyex.tv, you allow us, worldwide, free of charge and without exclusivity, to store, review, convert into the sizes and formats we serve, copy and show your upload, and to let channels, viewers and apps that use our API show it as part of the service. This ends when the upload is removed, except for backups, which expire, and for approved emotes that others already use.

Custom profile pictures and offline screens come with a cyex.tv subscription. They go live without a review, so the same rules apply from the moment you upload. When the subscription ends, your profile picture, offline screen and name font stop showing.

If you delete your account, approved emotes that other people already use in their sets remain active in those sets attributed to “Deleted user” so channels don’t break unexpectedly. Most emotes start unlisted: anyone with the link can see and use them, but search doesn’t show them until a moderator approves the listing. Uploads from accounts with enough [upload standing](/guidelines#standing) and some imported emotes are listed without waiting. Personal use is always reviewed. Staff may also merge duplicate emotes into an existing original so channels keep working, and only cyex.tv staff can transfer emote ownership between accounts.`,
    ),
    sec(
      'acceptable-use',
      'Acceptable use and API',
      `Don’t misuse cyex.tv or interfere with other people’s use of it. In particular, you agree not to:

Upload illegal, hateful, harassing, NSFW, or infringing content, or attempt to re-upload images that were taken down. Scrape private data, bypass rate limits or security controls, or overwhelm the API, WebSocket, or CDN with abusive traffic. Impersonate cyex.tv staff, Twitch, Kick, or another user, or distribute modified builds pretending to be the official cyex.tv extension.

Developers building bots, overlays, or chat clients may use our documented [APIs](/developers) within published rate limits and must respect takedowns, deleted emotes, and privacy boundaries.`,
    ),
    sec(
      'shop',
      'Shop, cosmetics, and refunds',
      `Emotes, sets, and channel tools are free. The [shop](/shop) offers optional digital cosmetics (chat badges, name paints, and bundles) for yourself or as a gift to another cyex.tv user, alongside subscriptions and [redeem codes](/redeem). Cosmetics have no cash value, can’t be traded or resold for real-world money, and remain tied to the account that holds them. We never add anything to your cart or sign you up for a paid plan without you choosing it.

Who sells to you: Everything new is sold through Link, a Stripe company, as Merchant of Record. It takes the payment, collects tax where it applies, sends your receipt and invoice, and answers questions about payments, under [its own terms](https://link.com/terms). Polar does the same only for subscriptions started there, until you cancel or move them. Your receipt shows which one sold to you. We provide the subscription and the cosmetics and are responsible for them working as described. Your card details never reach cyex.tv. Cosmetics are delivered automatically once the payment is confirmed.

Subscriptions: A subscription is monthly or yearly and adds the benefits shown under [Subscription](/me/subscription). It renews at the price shown until you cancel, which you can do at any time on that page; you then keep it until the end of the time you paid for. After it ends, badges and paints you earned stay yours, but you can wear them only while subscribed. Things you bought in the shop aren’t affected. A gifted month or year is a single payment and never renews.

Prices: The price and how often it renews are shown before you pay. A price change never affects time you already paid for, and we tell you before a higher price applies to your subscription, so you can cancel first.

Free trials: Some codes and offers start a free trial that needs payment details. Nothing is charged during the trial. The page says before the checkout whether it renews. If it does, it becomes a paid monthly subscription when the free days end, unless you cancel before then. If it doesn’t, it ends by itself.

Codes: Codes and offers are once per person, or once for each platform you link if the offer says so: a login that already used one can’t use it again on another account. Codes have no cash value. They can expire, run out, or be turned off if they were misused or issued by mistake. A code that needs a checkout is held for you for up to 2 hours, never past its own end, and counts as used only when you finish.

Right to withdraw: If you are a consumer in the EU or the UK, you can cancel a purchase within 14 days of getting access to it, without giving a reason. For purchases through Link, contact [Link support](https://support.link.com/topics/sold-through-link) and give “cooling-off period” as the reason. You can also write to support@cyex.tv and we’ll help you.

Other refunds: Link takes refund requests for 60 days after a purchase and decides them under its own rules, which usually don’t cover a change of mind or unused subscription time. For Polar, its buyer terms apply. If something you bought doesn’t arrive or doesn’t work, write to support@cyex.tv. Your legal rights always stay as they are.

After a refund: If a payment is refunded in full, or we lose a chargeback, what you bought is taken back, from the recipient too if it was a gift, unless the account also has it another way (another order, a code, or a staff grant). If only one item of an order is refunded, only that item is taken back. If a subscription payment is refunded, its time ends at once and it stops renewing. Badges and paints you earned with your own subscription stay yours, but you can wear them only while subscribed.`,
    ),
    sec(
      'moderation',
      'Moderation, takedowns, and enforcement',
      `We may reject, unlist, merge, or remove any emote, set, profile picture, offline screen, or other profile content that violates these terms, our [Emote guidelines](/guidelines), or applicable law, or in response to a valid copyright or privacy takedown request. Taken-down pictures are removed from all sets, deleted from storage, and blocked from being uploaded again.

We may also restrict an account’s ability to upload emotes, pictures or offline screens, or to file reports, or block account access entirely, for repeated or severe violations. If we block an account without an end date, its subscription stops renewing. A block for a limited time doesn’t stop it; cancel with the payment provider or write to support@cyex.tv. A block for breaking these terms gives no right to a refund of cosmetics already delivered, except where the law gives you one.

How we decide: Moderators review uploads and reports. Pictures that match one we took down are refused automatically, for emotes also near copies, and accounts with enough upload standing are listed without waiting for review. If your upload is removed or your account is restricted and you think that’s wrong, email support@cyex.tv. A person reads every appeal.

To report infringing or unlawful content, use the Report button on an emote’s page or email abuse@cyex.tv with the emote’s URL, details of the claim, and your contact information. See [Takedowns](/takedowns).`,
    ),
    sec(
      'disclaimers',
      'Availability, disclaimers, and liability',
      `cyex.tv is provided “as is” and “as available.” We work to keep the service reliable, but we can’t promise uninterrupted uptime or guarantee that changes made by Twitch, Kick, or browser vendors won’t temporarily affect the extension or integrations.

We are liable without limit where we act with intent or gross negligence, and for death or personal injury. Otherwise, as far as the law allows, cyex.tv and its operators aren’t liable for indirect damage, lost profit or lost data arising from your use of (or inability to use) the service. Your legal rights as a consumer, including for digital products that don’t work as described, stay as they are.`,
    ),
    sec(
      'changes',
      'Governing law, changes, and contact',
      `cyex.tv is operated from Switzerland. These terms and any dispute arising from them are governed by the laws of Switzerland, excluding its conflict-of-law rules, without limiting any mandatory consumer protection rights under the laws of the country where you live.

We may change these terms when the service, the law or security requires it. We update the effective date at the top of this page and announce important changes on cyex.tv before they apply. If you don’t agree, you can cancel your subscription and delete your account before then. Changes don’t affect purchases you already made.

Ending: You can stop using cyex.tv and delete your account at any time under [Account](/me/settings/account). Your subscription then stops renewing; paid time that is left isn’t refunded unless the law requires it.

Questions about these terms or your purchases: support@cyex.tv. Legal notices and takedown requests: abuse@cyex.tv. Authorities can use the same address.`,
    ),
  ];

  // The index groups the sections like the other docs pages do.
  const pick = (ids: string[]) => SECTIONS.filter((s) => ids.includes(s.id));
  const GROUPS = [
    { title: 'Using cyex.tv', sections: pick(['using-cyex-tv', 'accounts', 'content', 'acceptable-use']) },
    { title: 'Shop and enforcement', sections: pick(['shop', 'moderation']) },
    { title: 'Legal', sections: pick(['disclaimers', 'changes']) },
  ];

  let root: HTMLDivElement;
  onMount(() => initDocs(root, { filter: false }));
</script>

<svelte:head>
  <title>Terms of service - cyex.tv</title>
  <meta name="description" content="Terms of service for cyex.tv: accounts, uploaded emotes, acceptable use, shop cosmetics and payments, moderation, and takedowns." />
  <meta property="og:title" content="Terms of service" />
</svelte:head>

{#snippet chev()}
  <svg viewBox="0 0 10 10" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M3 1.5 6.5 5 3 8.5" /></svg>
{/snippet}

<div class="docs legal" bind:this={root}>
  <RailLayout>
    {#snippet rail()}
    <aside class="docs-nav" aria-label="Terms index">
      <details class="nav-toc">
        <summary>Contents</summary>
        <nav class="nav-scroll" aria-label="Contents">
          {#each GROUPS as g (g.title)}
            <div class="nav-group">
              <div class="nav-group-title"><span class="group-name" title={g.title}>{g.title}</span><span class="group-count" aria-hidden="true">{g.sections.length}</span></div>
              {#each g.sections as s (s.id)}
                <a class="nav-item" href="#{s.id}"><span class="nav-label">{s.title}</span></a>
              {/each}
            </div>
          {/each}
        </nav>
      </details>
    </aside>
    {/snippet}

    <div class="docs-split">
    <div class="docs-body" id="terms-body" tabindex="-1">
      <header class="docs-title">
        <div>
          <h1>Terms of service</h1>
          <p>The rules for using cyex.tv, uploading emotes, and purchasing cosmetics. Effective {EFFECTIVE}.</p>
        </div>
      </header>

      {#each SECTIONS as s, i (s.id)}
        <section class="guide rule" id={s.id} aria-labelledby="{s.id}-title">
          <p class="num" aria-hidden="true">Section {i + 1}</p>
          <h2 id="{s.id}-title">{s.title}</h2>
          <Prose paras={s.paras} />
        </section>
      {/each}

      <p class="docs-end">Also see our <a href="/privacy">Privacy policy</a> and <a href="/guidelines">Emote guidelines</a>. Legal or takedown notices: <a href="mailto:abuse@cyex.tv">abuse@cyex.tv</a>.</p>
    </div>

    <aside class="dp-panel" aria-label="Terms summary">
      <section class="dp-sec" aria-labelledby="tp-glance">
        <h2 class="dp-label" id="tp-glance">At a glance</h2>
        <dl class="dp-facts">
          <div class="dp-fact"><dt>Effective</dt><dd class="mono">{EFFECTIVE}</dd></div>
          <div class="dp-fact"><dt>Operated from</dt><dd>Switzerland</dd></div>
          <div class="dp-fact"><dt>Governing law</dt><dd>Swiss law</dd></div>
          <div class="dp-fact"><dt>Minimum age</dt><dd>13+ (or local consent age)</dd></div>
          <div class="dp-fact"><dt>Payments</dt><dd>Stripe (older subscriptions: Polar)</dd></div>
          <div class="dp-fact"><dt>Source license</dt><dd>AGPL-3.0</dd></div>
          <div class="dp-fact"><dt>Contact</dt><dd><a href="mailto:support@cyex.tv">support@cyex.tv</a></dd></div>
        </dl>
      </section>
      <section class="dp-sec" aria-labelledby="tp-more">
        <h2 class="dp-label" id="tp-more">Related</h2>
        <ul class="dp-rows">
          <li><a class="dp-row" href="/privacy"><span>Privacy policy</span>{@render chev()}</a></li>
          <li><a class="dp-row" href="/guidelines"><span>Emote guidelines</span>{@render chev()}</a></li>
          <li><a class="dp-row" href="/help"><span>Help</span>{@render chev()}</a></li>
          <li><a class="dp-row" href="/takedowns"><span>Takedowns</span>{@render chev()}</a></li>
        </ul>
      </section>
    </aside>
    </div>
  </RailLayout>
</div>

<style>
  .legal .rule { max-width: var(--measure); margin: 0; padding: 22px 0; border-bottom: 1px solid var(--border); }
  .legal .rule:first-of-type { border-top: 1px solid var(--border); }
  .legal .num { margin: 0 0 4px; font-family: var(--font-mono); font-size: var(--t-fine); font-weight: 500; text-transform: uppercase; letter-spacing: .06em; color: var(--dim); font-variant-numeric: tabular-nums; }
  .legal .rule h2 { margin: 0 0 10px; }
  .legal .rule :global(p:not(.num)) { margin: 0 0 10px; line-height: 1.65; color: var(--muted); }
  .legal .rule :global(p:last-child) { margin-bottom: 0; }
</style>
