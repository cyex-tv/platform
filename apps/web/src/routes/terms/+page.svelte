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

  const EFFECTIVE = '2026/12/28';

  type Section = { id: string; title: string; paras: Segment[][] };
  const sec = (id: string, title: string, body: string): Section => ({ id, title, paras: paragraphs(body) });

  const SECTIONS: Section[] = [
    sec(
      'using-cyex-tv',
      'Using cyex.tv',
      `These terms govern your use of the cyex.tv website, public and authenticated APIs, browser extension, and related services (together, “cyex.tv”). By accessing or using cyex.tv, you agree to these terms and our [Emote guidelines](/guidelines).

cyex.tv is an independent service and is not affiliated with, endorsed by, or sponsored by Twitch or Kick. You must also comply with Twitch’s and Kick’s own terms whenever you use cyex.tv alongside their platforms.

You must be at least 13 years old (or the minimum age required to consent to online services in your country) to create an account or make purchases on cyex.tv. The cyex.tv source code is open source under AGPL-3.0, which governs reuse of the code; these terms govern your use of the hosted cyex.tv service.`,
    ),
    sec(
      'accounts',
      'Accounts and editors',
      `You sign in to cyex.tv by linking a Twitch or Kick account via OAuth. You’re responsible for keeping your linked platform accounts, browser sessions, console tokens, and developer API keys secure, and for activity carried out through them.

If you add account editors to help manage your sets, channels, or equipped cosmetics, you’re responsible for the actions they take within the permissions you grant. You can change or revoke editor permissions at any time under [Editors](/me/settings/editors).

Creating or linking new accounts to bypass a restriction or account block isn’t allowed.`,
    ),
    sec(
      'content',
      'Emotes, pictures and offline screens',
      `You keep whatever ownership rights you hold in the emotes, titles, tags, profile pictures, and offline screens you upload. You confirm that you created the work or have permission to upload and share it on cyex.tv, and that it follows our [Emote guidelines](/guidelines).

By uploading to cyex.tv, you grant us a worldwide, non-exclusive, royalty-free license to host, convert into the sizes and formats we serve, cache via our CDN, and display your upload across cyex.tv, channel and personal sets, the browser extension, supported chat clients, and our public APIs. This license lasts while the upload remains hosted on cyex.tv.

Custom profile pictures and offline screens come with a cyex.tv subscription. They go live without a review, so the same rules apply from the moment you upload. An offline screen stops showing when the subscription ends.

If you delete your account, approved emotes that other people already use in their sets remain active in those sets attributed to “Deleted user” so channels don’t break unexpectedly. Every emote starts unlisted and goes through moderator review for public listing and personal use. Staff may also merge duplicate emotes into an existing original so channels keep working, and only cyex.tv staff can transfer emote ownership between accounts.`,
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
      `Emotes, sets, and channel tools are free. The [shop](/shop) offers optional digital cosmetics (chat badges, name paints, and bundles) for yourself or as a gift to another cyex.tv user, alongside [redeem codes](/redeem). Cosmetics only change how your name appears in chat; they have no cash value, can’t be traded or resold for real-world money, and remain tied to the account that holds them.

Payments, checkout, sales tax (VAT), and invoices are handled by a Merchant of Record. For new purchases that is Link (by Stripe). Subscriptions started through Polar keep renewing there until you cancel or move them. The checkout page and your receipt show which one sold to you. No card or payment details ever reach cyex.tv. A subscription renews until you cancel it, which you can do at any time; it then stays until the time you paid for ends. Cosmetics are delivered automatically once the payment is confirmed.

Refund requests are handled in accordance with that provider’s buyer terms and any mandatory consumer protection laws in your jurisdiction (or if a technical issue prevents delivery). If an order is fully refunded or charged back, the cosmetics it gave are taken back, unless the account also got them another way (another order, a code, or a staff grant).`,
    ),
    sec(
      'moderation',
      'Moderation, takedowns, and enforcement',
      `We may reject, unlist, merge, or remove any emote, set, profile picture, offline screen, or other profile content that violates these terms, our [Emote guidelines](/guidelines), or applicable law, or in response to a valid copyright or privacy takedown request. Taken-down pictures are removed from all sets, deleted from storage, and blocked from being uploaded again.

We may also restrict an account’s ability to upload emotes, pictures or offline screens, or to file reports, or block account access entirely, for repeated or severe violations. We aren’t obligated to refund cosmetics if an account is blocked for violating these terms.

To report infringing or unlawful content, use the Report button on an emote’s page or email abuse@cyex.tv with the emote’s URL, details of the claim, and your contact information. See [Takedowns](/takedowns).`,
    ),
    sec(
      'disclaimers',
      'Availability, disclaimers, and liability',
      `cyex.tv is provided “as is” and “as available.” We work to keep the service reliable, but we can’t promise uninterrupted uptime or guarantee that changes made by Twitch, Kick, or browser vendors won’t temporarily affect the extension or integrations.

To the fullest extent permitted by applicable law, cyex.tv and its operators aren’t liable for indirect, incidental, special, or consequential damages, or for loss of data, revenue, or goodwill arising from your use of (or inability to use) the service. Nothing in these terms limits liability that can’t legally be excluded under applicable law.`,
    ),
    sec(
      'changes',
      'Governing law, changes, and contact',
      `cyex.tv is operated from Switzerland. These terms and any dispute arising from them are governed by the laws of Switzerland, excluding its conflict-of-law rules, without limiting any mandatory consumer protection rights under the laws of the country where you live.

We may update these terms as cyex.tv grows or as legal requirements change. When we do, we’ll update the effective date at the top of this page (and note material changes in the [changelog](/changelog)). Continuing to use cyex.tv after an update takes effect means you accept the revised terms.

Questions about these terms, legal notices, or takedown requests can be sent to abuse@cyex.tv.`,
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
          <div class="dp-fact"><dt>Payments</dt><dd>Stripe (older: Polar), as Merchant of Record</dd></div>
          <div class="dp-fact"><dt>Source license</dt><dd>AGPL-3.0</dd></div>
          <div class="dp-fact"><dt>Contact</dt><dd><a href="mailto:abuse@cyex.tv">abuse@cyex.tv</a></dd></div>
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
