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

  const EFFECTIVE = '2027/01/02';

  type Section = { id: string; title: string; paras: Segment[][] };
  const sec = (id: string, title: string, body: string): Section => ({ id, title, paras: paragraphs(body) });

  const SECTIONS: Section[] = [
    sec(
      'what-we-collect',
      'What data we collect',
      `We keep only what’s needed to run cyex.tv and keep the platform safe.

Account and sign-in: When you sign in with Twitch or Kick, we store your numeric platform user ID, username (login), display name, and avatar URL. We never see your password, we don’t store your email address (even if Kick’s OAuth response includes one), and we don’t keep platform OAuth access tokens after sign-in completes.

Discord: If you connect Discord, we store the same details from there. While you have a subscription and are in our Discord server, we give your Discord account the subscriber role, so others in the server can see that you subscribe; we take it away when the subscription ends or you disconnect Discord. To set it, we compare the server’s member list with our subscribers and keep nothing from that list. Your Discord name and user ID show on your profile, and anyone who has your Discord user ID can look up your cyex.tv account and the Twitch and Kick names linked to it.

Content and activity: We store emotes you upload (including private original files used only for moderation and transcoding), your profile pictures and offline screens (converted; the original offline screen file is deleted afterwards, and we keep your last three), your emote sets with their schedules, linked channels, editor permissions, reports you submit, your private “Hide for me” lists, notifications and their settings, webhooks, and public profile activity entries. With an upload we may also store the country it came from (a two-letter code, never your IP address); only our staff see it, to review uploads. When an emote search finds nothing, we keep the text and how often it was searched for 90 days, without who searched.

Favorite emotes: If you switch on Sync favorites in the extension, we store which emotes they are (the service and the emote’s ID, no names or pictures) and when each was added. The list is private: only you can see it, in the extension, not your editors, our staff or your public profile. It is in your data export and is deleted with your account.

Moderation: We store your roles, your upload standing and its history, review decisions, restrictions with their reasons, and notes our staff write about an account. While a restriction runs, your public profile says that your account is temporarily or indefinitely restricted; what is restricted, why and until when is only shown to you and our staff. When our staff write you a message, we store it with who wrote it and when you first saw it, until your account is erased. A message can come from cyex.tv without a name. An audit log records who changed what and when, so mistakes and misuse can be traced.

Codes and offers: We store which redeem codes and offers you used, and when. While you’re in the checkout of a code, we also store that it’s held for you.

Developers: For API keys and tokens we store a hash, the name and when it was last used, and for keys also the requests per day, for 31 days. For apps we store what you entered about them (name, description, addresses, permissions) and how much they were used per day, for 90 days. Webhook addresses, their signing secrets and the last deliveries are stored so we can send them.

Bug reports: We store what you write, the page you were on, and your browser, system, window size and theme.

Sessions: When you’re signed in, we store a SHA-256 hash of your session token (never the raw token), the browser or app label it sends, and session timestamps so you can review and revoke sessions under [Account](/me/settings/account). After a wrong redeem code we store the IP address and account with the number of tries for up to two hours. Other limits on how often something can be done are counted in memory.

Abuse prevention: When you sign in to the website or use it while signed in, we store the IP address (for IPv6, only its network part), your browser label, and the first and last time we saw them. At sign-in we also set a random browser cookie and store a one-way hash of it. We use this only to recognize several accounts of one person, such as someone returning after a block, and to restrict addresses that abuse comes from. Only authorized staff can see it, a person decides what follows from it, and each entry is deleted 90 days after it was last used, or when your account is erased. We don’t record this for apps, bots or the browser extension. If we restrict an IP address, we keep it until 90 days after the restriction ends; the reason stays in our audit log, without the address. We never sell your IP address or use it for advertising.

Visitor count: To know how many people visit the website each day, we count each browser once per day from a one-way hash of its IP address and browser label, mixed with a random value that is deleted at the end of the day. No cookie is set, and only the daily total is kept.

Shop and billing: If you subscribe, or buy or gift something, we store the order or subscription (what it was, buyer, recipient, price, status and dates) and the payment provider’s IDs for the customer, subscription, payment and any refund. The provider gets your cyex.tv account ID with the checkout, so the payment reaches the right account. If our staff refund a payment, the reason they type stays with us; the payment provider doesn’t get it. Your card number, email and billing address go directly to the payment provider; we don’t store them.`,
    ),
    sec(
      'server-logs',
      'Server logs and security',
      `Like most websites, our server keeps a log of the requests it gets. This part covers everyone who visits cyex.tv or uses our API, with or without an account.

Request log: For each request to \`cyex.tv\` and \`api.cyex.tv\`, also from apps and the browser extension, our server records the time, IP address, the country that address belongs to, the address requested (including search words in it), the page you came from, your browser label and the result. We use it only to keep the service secure and working: to find and stop attacks and abuse, and to fix faults. The searchable log is deleted after about 14 days, also if you delete your account earlier. The server’s own system log holds the same lines for a limited time and overwrites itself.

Connection data: When a browser or app connects straight to our server, we also record how it sets up the encrypted connection (a “TLS fingerprint”), with the IP address, for about 14 days. It shows which kind of software connects, not who you are; many people share the same one. We use it only to recognize attack tools and bots. We don’t run scripts that read your screen, fonts or hardware to recognize your device.

Attacks: Our server checks traffic for known attack patterns and blocks addresses that attack it, automatically. A match is stored with the IP address for about 30 days. Urgent alerts reach our administrators through a notification service and can contain an IP address. If you were blocked by mistake, email privacy@cyex.tv.

Pictures: Our picture server (\`cdn.cyex.tv\`) keeps no access log and uses IP addresses only in memory, to limit requests.

Only our administrators can see these logs.`,
    ),
    sec(
      'legal-basis',
      'Why we may use your data',
      `To provide what you ask for: your account, uploads, sets, channels, purchases, subscriptions, codes and support. The legal ground is our contract with you (Art. 6(1)(b) GDPR). Without a Twitch, Kick or Discord ID, name and picture we can’t give you an account.

To keep the service safe and working: moderation, server logs, abuse prevention, backups, visitor counts and making sure an offer is used once per person. The legal ground is our legitimate interest in a safe and fair service (Art. 6(1)(f) GDPR).

To meet legal duties: billing and accounting records, and answers to authorities where the law requires them (Art. 6(1)(c) GDPR).

When you switch something on yourself, such as the optional features of the extension: your consent (Art. 6(1)(a) GDPR). You can take it back at any time by switching it off.

Right to object: You can object at any time to processing based on our legitimate interests. Email privacy@cyex.tv and say what it’s about.

No decision with legal or similarly serious effects on you is made by a computer alone. Limits, blocked addresses and pictures we already took down are handled automatically; a person looks at it if you ask.`,
    ),
    sec(
      'extension',
      'How the browser extension handles data',
      `The cyex.tv browser extension works on Twitch and Kick pages, and on your cyex.tv dashboard, where it can show and clear the emote counts your browser keeps for your channel. It needs no account and has no sign-in of its own unless you switch on Sync favorites, shows no ads and has no analytics or tracking. Chat is read in your browser to draw emotes, badges, paints and highlights; cyex.tv never logs, records or receives your chat messages. Your settings, highlight and ignore rules, hidden emotes, nicknames, notes and mentions stay in your browser’s own storage. Your browser may sync the settings and rules between your devices; notes, nicknames, hidden emotes and mentions stay on this one. If you allow notifications, they’re made on your device. Removing the extension deletes all of it.

On Twitch and Kick the extension also asks the site itself, as you, for details such as your own name and facts for user cards. The other services listed here are asked without cookies. Like any web request, each one also shows that service your IP address and browser label. Pictures load from the servers of the service they come from.

Always, for emotes, badges and paints: cyex.tv (\`api.cyex.tv\`, \`cdn.cyex.tv\`) gets the Twitch or Kick ID of the channel you have open, the IDs of people in its chat and, while you’re signed in there, your own ID, so your personal emotes are ready when you type; a live connection for updates stays open while the chat is. While a Twitch channel is offline, its offline screen is looked up by the channel’s ID and loaded from \`media.cyex.tv\` in the same way; you can switch that off. 7TV gets the channel’s ID and, when you open someone’s user card, that person’s ID (on Twitch also their username). BetterTTV and FrankerFaceZ get the channel’s ID. The cyex deck supporter badges (\`api.cyex.app\`) are downloaded as a whole list. You can switch each emote provider off in the settings.

Only when you use the feature, after your browser asked you for access to the host: recent chat history (\`recent-messages.zneix.eu\`) gets the channel’s name. Older messages and earlier names (\`logs.cyex.app\`) get the channel’s name and the person’s username or ID. Link previews (\`embed.cyex.app\`, \`braize.pajlada.com\`) get the link you point at. Translate (\`translate.googleapis.com\`) gets the one message you press it on. User card facts (\`api.ivr.fi\`) get that person’s username and the channel’s name, and roles in other channels (\`roles.tv\`) get that person’s Twitch ID. Badges of other chat apps are public lists that are downloaded whole. You can take each access back in your browser.

Sync favorites is off until you switch it on. You then connect the extension to your account on cyex.tv, and it sends your favorite emotes (from cyex.tv, 7TV, BetterTTV, FrankerFaceZ, Twitch and Kick) to cyex.tv so they are the same in your other browsers. That sign-in stays in this browser and can only read and change your favorites. Disconnect signs it out; the favorites stay in the browser.

Optional and off until you switch it on: “Share 7TV presence” sends your Twitch or Kick user ID and the channel’s ID to 7TV, so others see your 7TV badge and paint. “Load 7TV images from a mirror” loads 7TV’s pictures from \`cdn.lilb.dev\`, run by a third party, which then sees the picture requests instead of 7TV. “Help count channel emotes” checks whether a live channel needs a reporter using its platform and channel ID. One participating viewer at a time then sends cyexTV emote IDs and total counts, without cookies, chat text or viewer names. The channel owner can enable, pause or clear their estimates, and we keep daily totals for 30 UTC days.

The extension uses this data only for the features described here. We don’t sell it, pass it on for advertising or use it to judge creditworthiness. The use of information received from Google APIs will adhere to the [Chrome Web Store User Data Policy](https://developer.chrome.com/docs/webstore/program-policies/user-data-faq), including the Limited Use requirements.`,
    ),
    sec(
      'cookies',
      'Cookies and local storage',
      `cyex.tv sets only first-party cookies: an \`HttpOnly\`, \`Secure\`, \`SameSite=Lax\` session cookie that your browser keeps for 30 days from sign-in (on our side the session ends 30 days after it was last used); a sign-in cookie that lasts 10 minutes while you sign in; \`cyex_tv_browser\`, a random value set at sign-in for a year that is only sent to our sign-in address and helps us recognize several accounts of one person (you can block or delete it, and signing in still works); \`cyexAnnounceClosed\`, \`cyexPopupClosed\` and \`cyexShopBanner\`, which remember for a year which announcements, pop-ups and shop banners you closed; \`cyexCols\`, which remembers for a year how many columns your emote grid has; and \`cyexStaffBar\`, which only notes that a message from our staff is open as a banner, so the page keeps its place free. Cloudflare may set a short-lived security cookie to tell people from bots. The payment provider’s checkout may set its own cookies while you pay.

Your browser’s local and session storage keep your settings and view choices such as the light or dark theme, which account is signed in, your shop cart (including who a gift is for), and an order or code you’re in the middle of. This stays in your browser until you act on it.

We don’t use advertising cookies, cross-site tracking pixels, or third-party behavioral analytics.`,
    ),
    sec(
      'sharing',
      'Hosting, third-party services, and public data',
      `cyex.tv is operated from Switzerland, and our primary application server, database, and hosted emote and cosmetic storage run in Finland (EU). We don’t sell your personal data. We share data only with the services listed here, and with authorities where the law requires it:

Hosting: The company that hosts our server stores the data on it for us.

Cloudflare: Provides DNS for our domain. Requests to \`api.cyex.tv\`, \`cdn.cyex.tv\` and \`media.cyex.tv\` pass through its network, which protects them against attacks and keeps copies of public answers and pictures, so it handles your IP address and the request. It also stores offline screens. The website \`cyex.tv\` itself connects straight to our server.

CrowdSec: When an address attacks our server, CrowdSec receives that IP address, the kind of attack and the time, and it sends us a list of known attackers. Ordinary visits aren’t sent.

Twitch, Kick and Discord: Confirm who you are when you sign in or link an account. We also ask Twitch and Kick for public account details, for example when someone adds you by name. Twitch and Kick profile pictures load from their servers.

7TV, BetterTTV and FrankerFaceZ: Only when you ask for it. When you look for your emotes to import them, we send your Twitch user ID to all three and your Kick user ID to 7TV, and pictures of the emotes we find load from their servers. When someone who edits your set selects Check names, we ask them for your channel’s emotes by its Twitch or Kick ID.

cyex deck (\`api.cyex.app\`): Gets your Twitch user ID when you open your cosmetics here or change your deck badge. Its badge pictures load from that address.

Stripe: Handles everything bought new: shop items, gifts, subscriptions and codes that need a checkout. Its company Link is the Merchant of Record: it takes the payment and takes care of checkout, tax/VAT, receipts and refunds under [its own terms](https://link.com/terms) and privacy policy. It gets your cyex.tv account ID and what you’re buying.

Polar: Only for subscriptions started there before we moved to Stripe. They keep renewing through Polar, as Merchant of Record and under its own privacy policy, until you cancel or move them. If you move yours, you enter your payment details at Stripe again; we don’t pass them on. Nothing new is sold through Polar.

International transfers: Finland is within the EU/EEA, which Switzerland recognizes as providing an adequate level of data protection. Cloudflare, Twitch, Kick, Discord and our payment providers operate worldwide, so some requests or payment details may be processed outside Switzerland and the EU/EEA, mainly in the United States and the United Kingdom, under recognized safeguards like adequacy decisions, the Data Privacy Framework or Standard Contractual Clauses. Email us if you want to know which one applies.

Public by design: Your profile is publicly readable through the website and [API](/developers) so chat clients and extensions can display it. That is the names and user IDs of your linked accounts, your profile picture, the date you joined, roles, editors, channels with their active sets and offline screen, emote sets and uploads that aren’t private (uploads still waiting for review too), activity, upload standing with its history, event sets, how long you have been subscribed and who gifted it unless they stayed anonymous, every badge and paint you own, your name on emotes you uploaded and on changes you made to them, and the badge, name paint and name font you show. Accounts can be found by searching for their name. When and how you got a badge or paint isn’t public by default; account editors with the profile or a billing permission, and authorized staff, also see when your subscription ends.`,
    ),
    sec(
      'retention',
      'Retention, account deletion, and holds',
      `You can download a JSON export of your account data at any time while signed in under [Account](/me/settings/account). It holds the main parts of your account, not everything: for the rest, such as subscription periods, restrictions and their reasons (stops on profile pictures and offline screens are in it), upload standing, API keys, apps and webhooks, bug reports, imports, event sets, browser labels and the country of your uploads, email privacy@cyex.tv.

You can delete your account yourself under [Account](/me/settings/account) by confirming one of your linked logins. Your account is hidden immediately, your sessions end right away, and permanent erasure runs after a 30-day undo window. If you change your mind, sign back in within 30 days to restore it. API keys, tokens, webhooks on your channels and developer apps are deleted right away and don’t come back. An app our staff revoked or limited stops working right away and is deleted with your account. Your subscription stops renewing.

While your account is restricted or blocked, the delete button doesn’t work. Email privacy@cyex.tv instead and tell us your Twitch or Kick name; we’ll ask you to show that the login is yours. We look at each request, delete what we no longer need, and tell you what we keep and why. If you can’t sign in, you can ask for a copy of your data the same way.

Unless a time is given here, we keep data until you delete it or your account. Our staff can restore an emote you deleted for 7 days. After that its files are deleted, unless another emote uses the same file.

Backups: Database backups are made nightly and kept for about 14 days, so erased data leaves them after that. We may also keep a copy outside our server in case it is lost; erased data leaves that copy when it is next renewed.

After permanent erasure, your personal profile, linked identities, sets, favorite emotes, channels, cosmetics, profile pictures, offline screens, IP addresses, staff notes, messages from our staff, and notifications are deleted, along with your emotes and their files that nobody else uses. A narrow set of records stays on purpose: approved emotes still used in other people’s sets remain active there with their original file, attributed to “Deleted user” (with your uploader link removed; email us if one shows you or something personal); records of shop orders, subscription payments and gifted subscriptions stay for billing and accounting; which campaigns you claimed and which redeem codes you used stay, with the dates and nothing that leads to a payment, so an offer can’t be taken twice; reports and bug reports you sent stay for our staff, without who sent them; audit log entries keep who did what and when, and can keep names you gave to sets, emotes, apps and keys, while notes, reasons and descriptions are removed; hashes of taken-down images stay on our blocklist to prevent re-uploads; and when a Twitch, Kick or Discord login leaves a restricted or blocked account, we keep only its platform user ID and the restriction dates (no name or reason) so the restriction applies again if that login comes back; restrictions the account had stay with their kind and dates, without the reason; the same goes for limits our staff put on what an account or its apps may do, of which we keep only which limits they are and when an app was revoked; and for every login ever linked to cyex.tv we keep a SHA-256 hash of its platform and user ID (no name), which accounts it was on (their internal IDs), when it was first linked, and which of our free offers it was used for, so an offer or a code can’t be used twice with the same login and our staff can recognize several accounts of one person. The hash hides the ID, but someone who already knows the ID can check it.

When the owner of a set or their editors add, remove or rename emotes in it, the entry in our audit log is deleted after 400 days. Other entries stay as long as cyex.tv runs.`,
    ),
    sec(
      'rights',
      'Your rights and contact',
      `cyex.tv is operated from Switzerland under the Swiss Federal Act on Data Protection (FADP), and respects applicable rights under the EU GDPR and UK GDPR. Depending on where you live, you may have the right to access, export, correct, delete or restrict the use of your personal data, to get it in a portable format, to object to certain processing, and to take back consent. Most of these are self-service under [Account](/me/settings/account). For everything else, email us; we answer within 30 days. Your name and picture come from Twitch or Kick and update each time you sign in.

For a privacy request or a question about this policy, email privacy@cyex.tv. To report personal information uploaded without consent, email abuse@cyex.tv. If you email us, we use your email address only to respond to your request. You also have the right to lodge a complaint with the Swiss Federal Data Protection and Information Commissioner (FDPIC) or your local data protection authority.

Children: cyex.tv isn’t meant for children under 13. If a child gave us data without the permission they needed, email privacy@cyex.tv and we’ll delete it.

If this policy changes in a way that matters to you, we announce it on cyex.tv before it applies.`,
    ),
  ];

  // The index groups the sections like the other docs pages do.
  const pick = (ids: string[]) => SECTIONS.filter((s) => ids.includes(s.id));
  const GROUPS = [
    { title: 'Your data', sections: pick(['what-we-collect', 'server-logs', 'legal-basis', 'extension', 'cookies']) },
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
          <div class="dp-fact"><dt>Request logs</dt><dd>About 14 days</dd></div>
          <div class="dp-fact"><dt>IP addresses of accounts</dt><dd>90 days</dd></div>
          <div class="dp-fact"><dt>Ad trackers</dt><dd>None</dd></div>
          <div class="dp-fact"><dt>Chat messages</dt><dd>Never logged</dd></div>
          <div class="dp-fact"><dt>Deletion window</dt><dd>30 days</dd></div>
          <div class="dp-fact"><dt>Contact</dt><dd><a href="mailto:privacy@cyex.tv">privacy@cyex.tv</a></dd></div>
          <div class="dp-fact"><dt>Payments</dt><dd>Stripe (older subscriptions: Polar)</dd></div>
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
