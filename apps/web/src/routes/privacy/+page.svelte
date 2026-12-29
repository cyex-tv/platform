<script lang="ts">
  // /privacy: Privacy policy for cyex.tv, using the shared cyex docs layout (like /guidelines and
  // /terms). Reflects cyex.tv's actual data model (ADR 0003, 0009, 0016, 0019): no passwords or
  // emails stored, IP addresses and a browser cookie kept 90 days against abuse (ADR 0097), local-only extension chat processing, Stripe (Link) and, for older subscriptions, Polar as Merchant of Record, 30-day deletion
  // undo window, and ban-evasion identity holds.
  import '$lib/docs/docs.css';
  import { onMount } from 'svelte';
  import { initDocs } from '$lib/docs/behaviour';
  import Prose from '$lib/docs/Prose.svelte';
  import { paragraphs, type Segment } from '$lib/docs/example';
  import RailLayout from '$lib/shell/RailLayout.svelte';

  const EFFECTIVE = '2026/12/29';

  type Section = { id: string; title: string; paras: Segment[][] };
  const sec = (id: string, title: string, body: string): Section => ({ id, title, paras: paragraphs(body) });

  const SECTIONS: Section[] = [
    sec(
      'what-we-collect',
      'What data we collect',
      `We keep only what’s needed to run cyex.tv and keep the platform safe.

Account and sign-in: When you sign in with Twitch or Kick, we store your numeric platform user ID, username (login), display name, and avatar URL. We never see your password, we don’t store your email address (even if Kick’s OAuth response includes one), and we don’t keep platform OAuth access tokens after sign-in completes.

Discord: If you connect Discord, we store the same details from there. While you have a subscription and are in our Discord server, we give your Discord account the subscriber role, so others in the server can see that you subscribe; we take it away when the subscription ends or you disconnect Discord. To set it, we compare the server’s member list with our subscribers and keep nothing from that list. Your Discord name and user ID show on your profile, and anyone who has your Discord user ID can look up your cyex.tv account and the Twitch and Kick names linked to it.

Content and activity: We store emotes you upload (including private original files used only for moderation and transcoding), your profile pictures and offline screens (converted; the original offline screen file is deleted afterwards, and we keep your last three), your emote sets, linked channels, editor permissions, reports you submit, your private “Hide for me” lists, notifications, webhooks, and public profile activity entries. With each upload we also store the country it came from, as Cloudflare reports it (a two-letter code, never your IP address); only our staff see it, to review uploads. When an emote search finds nothing, we keep the text and how often it was searched for 90 days, without who searched.

Sessions and security: When you’re signed in, we store a SHA-256 hash of your session token (never the raw token), your browser or app user-agent label, and session timestamps so you can review and revoke sessions under [Account](/me/settings/account). Your IP address is also used for rate limits and lockouts. That happens in memory, with two exceptions: after a wrong redeem code we store it with the number of tries for up to two hours, and when we turn a request away because too many came at once, our server’s log notes it with the path of that request. The log overwrites itself once it is full.

Abuse prevention: When you sign in to the website or use it while signed in, we store the IP address (for IPv6, only its network part), your browser label, and the first and last time we saw them. At sign-in we also set a random browser cookie and store a one-way hash of it. We use this only to recognize several accounts of one person, such as someone returning after a block, and to restrict addresses that abuse comes from. Only authorized staff can see it, a person decides what follows from it, and each entry is deleted 90 days after it was last used, or when your account is erased. We rely on our legitimate interest in keeping cyex.tv safe; you can object by emailing privacy@cyex.tv. We don’t use device fingerprinting, and we don’t record this for apps, bots or the browser extension. If we restrict an IP address, we keep it with the reason until 90 days after the restriction ends. Our CDN’s access logs record it for a short time (rotated automatically), and Cloudflare handles it as our network provider. We never sell your IP address or use it for advertising.

Visitor count: To know how many people visit the website each day, we count each browser once per day from a one-way hash of its IP address and browser label, mixed with a random value that is deleted at the end of the day. No cookie is set, and only the daily total is kept.

Shop and billing: If you subscribe, or buy or gift something, we store the order or subscription (what it was, buyer, recipient, price, status and dates) and the payment provider’s IDs for the customer, subscription, payment and any refund. The provider gets your cyex.tv account ID with the checkout, so the payment reaches the right account. If our staff refund a payment, the reason they type stays with us; the payment provider doesn’t get it. Your card number, email and billing address go directly to the payment provider; we don’t store them.`,
    ),
    sec(
      'extension',
      'How the browser extension handles data',
      `The cyex.tv browser extension works on Twitch and Kick pages. It has no account and no sign-in of its own, shows no ads and has no analytics or tracking. Chat is read in your browser to draw emotes, badges, paints and highlights; cyex.tv never logs, records or receives your chat messages. Your settings, highlight and ignore rules, hidden emotes, nicknames, notes and mentions stay in your browser’s own storage, which your browser may sync between your devices. Removing the extension deletes them.

To show chat features the extension contacts the services listed here, without cookies. Like any web request, each one also shows that service your IP address and browser label.

Always, for emotes, badges and paints: cyex.tv (\`api.cyex.tv\`, \`cdn.cyex.tv\`) gets the Twitch or Kick ID of the channel you have open and the IDs of people in its chat, and a live connection for updates stays open while the chat is. While a Twitch channel is offline, its offline screen is looked up by the channel’s ID and loaded from \`media.cyex.tv\` in the same way; you can switch that off. 7TV gets the channel’s ID and, when you open someone’s user card, that person’s ID (on Twitch also their username). BetterTTV and FrankerFaceZ get the channel’s ID. The cyex deck supporter badges (\`api.cyex.app\`) are downloaded as a whole list. You can switch each emote provider off in the settings.

Only when you use the feature, after your browser asked you for access to the host: recent chat history (\`recent-messages.zneix.eu\`) gets the channel’s name. Older messages and earlier names (\`logs.cyex.app\`) get the channel’s name and the person’s username or ID. Link previews (\`embed.cyex.app\`, \`braize.pajlada.com\`) get the link you point at. Translate (\`translate.googleapis.com\`) gets the one message you press it on. User card facts (\`api.ivr.fi\`) get that person’s username and the channel’s name, and roles in other channels (\`roles.tv\`) get that person’s Twitch ID. Badges of other chat apps are public lists that are downloaded whole. You can take each access back in your browser.

Optional and off until you switch it on: “Share 7TV presence” sends your Twitch or Kick user ID and the channel’s ID to 7TV, so others see your 7TV badge and paint. “Load 7TV images from a mirror” loads 7TV’s pictures from \`cdn.lilb.dev\`, run by a third party, which then sees the picture requests instead of 7TV. “Help count channel emotes” checks whether a live channel needs a reporter using its platform and channel ID. One participating viewer at a time then sends cyexTV emote IDs and total counts, without cookies, chat text or viewer names. The channel owner can enable, pause or clear their estimates, and we keep daily totals for 30 UTC days.

The extension uses this data only for the features described here. We don’t sell it, pass it on for advertising or use it to judge creditworthiness. The use of information received from Google APIs will adhere to the [Chrome Web Store User Data Policy](https://developer.chrome.com/docs/webstore/program-policies/user-data-faq), including the Limited Use requirements.`,
    ),
    sec(
      'cookies',
      'Cookies and local storage',
      `cyex.tv sets only first-party cookies: an \`HttpOnly\`, \`Secure\`, \`SameSite=Lax\` session cookie that your browser keeps for 30 days from sign-in (on our side the session ends 30 days after it was last used); a short-lived OAuth state cookie during sign-in; \`cyex_tv_browser\`, a random value set at sign-in for a year that is only sent when you sign in and helps us recognize several accounts of one person; \`cyexAnnounceClosed\`, \`cyexPopupClosed\` and \`cyexShopBanner\`, which remember for a year which announcements, pop-ups and shop banners you closed; and \`cyexCols\`, which remembers for a year how many columns your emote grid has. We also use browser local storage for interface preferences like your light or dark theme, and to remember which account is signed in. The payment provider’s checkout may set its own cookies while you pay.

We don’t use advertising cookies, cross-site tracking pixels, or third-party behavioral analytics.`,
    ),
    sec(
      'sharing',
      'Hosting, third-party services, and public data',
      `cyex.tv is operated from Switzerland, and our primary application server, database, and hosted emote and cosmetic storage run in Finland (EU). We don’t sell your personal data. We share data only with the services listed here:

Hosting and backups: The company that hosts our server and the storage that holds our backups keep the data stored there for us.

Cloudflare: Provides DNS, TLS, tunnel routing, DDoS protection, and edge caching for \`cyex.tv\`, \`api.cyex.tv\`, \`cdn.cyex.tv\`, and \`media.cyex.tv\`. It also stores offline screens.

Twitch, Kick and Discord: Confirm who you are when you sign in or link an account. Twitch and Kick profile pictures load from their servers.

7TV, BetterTTV and FrankerFaceZ: Only when you ask for it. When you look for your emotes to import them, we send your Twitch user ID to all three and your Kick user ID to 7TV, and pictures of the emotes we find load from their servers. When someone who edits your set selects Check names, we ask them for your channel’s emotes by its Twitch or Kick ID.

cyex deck (\`api.cyex.app\`): Gets your Twitch user ID when you open your cosmetics here or change your deck badge. Its badge pictures load from that address.

Stripe: Handles new shop, gift and subscription purchases. Its company Link sells to you as Merchant of Record and takes care of checkout, tax/VAT, receipts and refunds under its own privacy policy.

Polar: Handled purchases before we moved to Stripe. Subscriptions started there keep renewing through Polar, also as Merchant of Record and under its own privacy policy, until you cancel or move them. If you move yours, you enter your payment details at Stripe again; we don’t pass them on. Your receipt shows which one sold to you. For codes that require checkout, the payment provider processes payment details under its own privacy policy.

International transfers: Finland is within the EU/EEA, which Switzerland recognizes as providing an adequate level of data protection. Because Cloudflare’s global edge network, Twitch, Kick and our payment providers operate internationally, some requests or payment details may be processed outside Switzerland and the EU/EEA (such as in the US or UK) under recognized transfer safeguards like adequacy decisions or Standard Contractual Clauses.

Public by design: Your profile is publicly readable through the website and [API](/developers) so chat clients and extensions can display it. That is the names of your linked accounts (for Discord also your user ID), your profile picture, roles, editors, channels with their active sets and offline screen, emote sets and uploads that aren’t private (uploads still waiting for review too), activity, upload standing with its history, event sets, how long you have been subscribed and who gifted it unless they stayed anonymous, every badge and paint you own, and the badge, name paint and name font you show. When and how you got a badge or paint isn’t public by default; account editors with the profile permission and authorized staff also see when your subscription ends.`,
    ),
    sec(
      'retention',
      'Retention, account deletion, and holds',
      `You can download a JSON export of your account data at any time while signed in under [Account](/me/settings/account). It doesn’t hold everything: for subscription periods, account restrictions and their reasons, upload standing, API keys, tokens, apps and webhooks, bug reports, imports, event sets and the country of your uploads, email privacy@cyex.tv.

You can delete your account yourself under [Account](/me/settings/account) by confirming one of your linked logins. Your account is hidden immediately, your sessions end right away, and permanent erasure runs after a 30-day undo window. If you change your mind, sign back in within 30 days to restore it. Database backups are made nightly and kept for 14 days, so erased data leaves them after that. They and a nightly copy of the uploaded pictures are also stored outside our server.

After permanent erasure, your personal profile, linked identities, sets, channels, cosmetics, profile pictures, offline screens, IP addresses, staff notes, and notifications are deleted, along with your emotes and their files that nobody else uses. A narrow set of records stays on purpose: approved emotes still used in other people’s sets remain active there attributed to “Deleted user” (with your uploader link removed); records of shop orders, subscription payments and gifted subscriptions stay for billing and accounting; which campaigns you claimed and which redeem codes you used stay, with the dates and nothing that leads to a payment, so an offer can’t be taken twice; bug reports you sent stay for our staff, without who sent them; audit log entries keep structural metadata while personal free-text notes and reasons are scrubbed; hashes of taken-down images stay on our blocklist to prevent re-uploads; and when a Twitch or Kick login leaves a restricted or blocked account, we keep only its platform user ID and the restriction dates (no name or reason) so the restriction applies again if that login comes back; the same goes for limits our staff put on what an account or its apps may do, of which we keep only which limits they are and when an app was revoked; and for every login ever linked to cyex.tv we keep a SHA-256 hash of its platform and user ID (no name), which accounts it was on (their internal IDs), and which of our free offers it was used for, so an offer can’t be claimed twice with the same login. Restricted or blocked accounts can’t be deleted.

When the owner of a set or their editors add, remove or rename emotes in it, the entry in our audit log is deleted after 400 days.`,
    ),
    sec(
      'rights',
      'Your rights and contact',
      `cyex.tv is operated from Switzerland under the Swiss Federal Act on Data Protection (FADP), and respects applicable rights under the EU GDPR and UK GDPR. Depending on where you live, you may have the right to access, export, correct, or delete your personal data, or object to certain processing. Most of these are self-service under [Account](/me/settings/account). Your name and picture come from Twitch or Kick and update each time you sign in.

For a privacy request or a question about this policy, email privacy@cyex.tv. To report personal information uploaded without consent, email abuse@cyex.tv. If you email us, we use your email address only to respond to your request. You also have the right to lodge a complaint with the Swiss Federal Data Protection and Information Commissioner (FDPIC) or your local data protection authority.`,
    ),
  ];

  // The index groups the sections like the other docs pages do.
  const pick = (ids: string[]) => SECTIONS.filter((s) => ids.includes(s.id));
  const GROUPS = [
    { title: 'Your data', sections: pick(['what-we-collect', 'extension', 'cookies']) },
    { title: 'Sharing and your rights', sections: pick(['sharing', 'retention', 'rights']) },
  ];

  let root: HTMLDivElement;
  onMount(() => initDocs(root, { filter: false }));
</script>

<svelte:head>
  <title>Privacy policy - cyex.tv</title>
  <meta name="description" content="How cyex.tv handles your data: Twitch and Kick OAuth, local-only browser extension processing, no ad trackers, payments, and 30-day account deletion." />
  <meta property="og:title" content="Privacy policy" />
</svelte:head>

{#snippet chev()}
  <svg viewBox="0 0 10 10" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M3 1.5 6.5 5 3 8.5" /></svg>
{/snippet}

<div class="docs legal" bind:this={root}>
  <RailLayout>
    {#snippet rail()}
    <aside class="docs-nav" aria-label="Privacy index">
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
    <div class="docs-body" id="privacy-body" tabindex="-1">
      <header class="docs-title">
        <div>
          <h1>Privacy policy</h1>
          <p>What cyex.tv stores, what stays on your device, and how to export or delete your data. Effective {EFFECTIVE}.</p>
        </div>
      </header>

      {#each SECTIONS as s, i (s.id)}
        <section class="guide rule" id={s.id} aria-labelledby="{s.id}-title">
          <p class="num" aria-hidden="true">Section {i + 1}</p>
          <h2 id="{s.id}-title">{s.title}</h2>
          <Prose paras={s.paras} />
        </section>
      {/each}

      <p class="docs-end">Manage your data and sessions under <a href="/me/settings/account">Account</a>. Privacy questions: <a href="mailto:privacy@cyex.tv">privacy@cyex.tv</a>. Personal-image takedowns: <a href="mailto:abuse@cyex.tv">abuse@cyex.tv</a>.</p>
    </div>

    <aside class="dp-panel" aria-label="Privacy summary">
      <section class="dp-sec" aria-labelledby="pp-glance">
        <h2 class="dp-label" id="pp-glance">At a glance</h2>
        <dl class="dp-facts">
          <div class="dp-fact"><dt>Effective</dt><dd class="mono">{EFFECTIVE}</dd></div>
          <div class="dp-fact"><dt>Operated from</dt><dd>Switzerland</dd></div>
          <div class="dp-fact"><dt>Primary server</dt><dd>Finland (EU)</dd></div>
          <div class="dp-fact"><dt>Passwords stored</dt><dd>None</dd></div>
          <div class="dp-fact"><dt>Email stored</dt><dd>None</dd></div>
          <div class="dp-fact"><dt>IP addresses</dt><dd>90 days</dd></div>
          <div class="dp-fact"><dt>Ad trackers</dt><dd>None</dd></div>
          <div class="dp-fact"><dt>Chat messages</dt><dd>Never logged</dd></div>
          <div class="dp-fact"><dt>Deletion window</dt><dd>30 days</dd></div>
          <div class="dp-fact"><dt>Contact</dt><dd><a href="mailto:privacy@cyex.tv">privacy@cyex.tv</a></dd></div>
          <div class="dp-fact"><dt>Payments</dt><dd>Stripe (older: Polar)</dd></div>
        </dl>
      </section>
      <section class="dp-sec" aria-labelledby="pp-more">
        <h2 class="dp-label" id="pp-more">Related</h2>
        <ul class="dp-rows">
          <li><a class="dp-row" href="/me/settings/account"><span>Export or delete data</span>{@render chev()}</a></li>
          <li><a class="dp-row" href="/terms"><span>Terms of service</span>{@render chev()}</a></li>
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
