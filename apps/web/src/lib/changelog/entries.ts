// What changed on cyex.tv, newest first: /changelog reads this, and the account menu's
// "What's new" dot compares the newest `id` with the one this device last saw (seen.svelte.ts).
// /changelog shows one block per day, each entry a titled part of it, so a day with several
// changes still has one date. Each entry: the day it shipped (yyyy-mm-dd, shown as 2026/11/20),
// a short title, and a few lines in plain words about what you can now do. Staff-only changes
// stay out: this page is public.

export type Entry = {
  /** Stable, unique: the anchor on /changelog and what "seen" remembers. */
  id: string;
  date: string;
  title: string;
  items: string[];
};

export const ENTRIES: Entry[] = [
  {
    id: '2027-01-02-clearer-restrictions',
    date: '2027-01-02',
    title: 'Clearer restrictions',
    items: [
      'If something on your account is restricted, your profile now shows you what it is and counts down to when it ends. If you can’t sign in because of it, the sign-in page tells you until when.',
      'Other people only see that an account is temporarily or indefinitely restricted, never why.',
      'The team can now send you a message, in your inbox, as a banner or as a pop-up.',
    ],
  },
  {
    id: '2027-01-02-channel-order',
    date: '2027-01-02',
    title: 'Channels in order of role',
    items: [
      'The channels that added an emote are now sorted by role, then by who added it last. The order follows along when someone gets or loses a role.',
    ],
  },
  {
    id: '2027-01-02-sync-favorites',
    date: '2027-01-02',
    title: 'Keep your extension favorites',
    items: [
      'With the next extension version, you can connect your account to keep your favorite emotes when you reinstall it or use another browser.',
    ],
  },
  {
    id: '2027-01-01-topic-jumps',
    date: '2027-01-01',
    title: 'Topics land where you click',
    items: [
      'In the changelog and the API docs, picking a topic in the menu takes you right to its title, in one smooth move, and the menu highlights the one you picked.',
    ],
  },
  {
    id: '2027-01-01-try-on-room',
    date: '2027-01-01',
    title: 'More room to try things on',
    items: [
      'In the shop, the list of your own badges, paints and fonts uses all the space in the pop-up and always shows whole rows.',
      'Point at any of them to see its name.',
      'Scrolling a list inside a pop-up or page no longer moves what is behind it.',
    ],
  },
  {
    id: '2027-01-01-import-art',
    date: '2027-01-01',
    title: 'A calmer, cleaner welcome',
    items: [
      'The box in “Bring your emotes with you” no longer flickers: emotes now drop right into it. The gift boxes have cleaner edges and ribbons too.',
    ],
  },
  {
    id: '2027-01-01-default-set',
    date: '2027-01-01',
    title: 'Your first set works right away',
    items: [
      'New accounts show the set named after them in their chat from the start. If you never picked an active set, yours is on now too. You can change it in Channels.',
      '“Add to…” on an emote lists all your sets, the one you’re adding to as well.',
    ],
  },
  {
    id: '2027-01-01-monthly-notification',
    date: '2027-01-01',
    title: 'One notification for your monthly cosmetics',
    items: [
      'A new month’s cosmetics arrive as one notification instead of one for each. It opens your subscription page, where you see them all.',
      'The subscription page says it more clearly: monthly cosmetics are yours to keep, and you can use them while your subscription is active.',
    ],
  },
  {
    id: '2027-01-01-shop-at-a-glance',
    date: '2027-01-01',
    title: 'Buy and try on right in the shop',
    items: [
      'Every item has its own Buy button. Press its picture to try it on.',
      'Try any name font together with an item, next to your own badges and paints. Wearing a font is for subscribers.',
      'Subscribers see how long theirs runs at the top of the shop, with the way to manage it.',
      'How long an item is on sale now stands under its name instead of on the picture.',
      'Importing your emotes after signing up has a new look.',
    ],
  },
  {
    id: '2027-01-01-new-shop',
    date: '2027-01-01',
    title: 'A new shop page',
    items: [
      'Every item is shown on your own name, with one of them large.',
      'Opening an item lets you try it on, and see it in a chat you can switch between dark and light.',
      'Mix it with any badge or paint you already own to see the combination before you buy. Nothing you wear changes.',
      'The amounts in your orders line up, whatever an order’s status is.',
    ],
  },
  {
    id: '2027-01-01-subscription-for-everyone',
    date: '2027-01-01',
    title: 'The subscription page is open to everyone',
    items: [
      'Subscription is in the menu for everyone, and you can subscribe right at the top of it.',
      'The month ladder shows how far you are to the next step in percent. If your subscription has ended, it shows where you left off.',
    ],
  },
  {
    id: '2027-01-01-free-days-first',
    date: '2027-01-01',
    title: 'Free days come before your next payment',
    items: [
      'Have a subscription and get free days, from a gift, a code or a shop item? Your next payment now moves back by that many days.',
      'Subscription and Billing show the exact day of your next charge and the amount. If you don’t renew, they show the day your time runs out.',
      'Shop items can include subscription days. They come after all the time you have.',
    ],
  },
  {
    id: '2027-01-01-monthly-cosmetics-on-time',
    date: '2027-01-01',
    title: 'Monthly cosmetics arrive on time',
    items: [
      'New subscriber paints and badges are yours within seconds of their start, instead of up to an hour or more later.',
      'They show on your Subscription page right then, also when you already have it open.',
      'Name fonts only show on your Cosmetics page while you’re subscribed. Your pick is kept for when you come back.',
    ],
  },
  {
    id: '2026-12-31-denied-stays-unlisted',
    date: '2026-12-31',
    title: 'Denied emotes stay usable',
    items: [
      'When a moderator denies an emote’s public listing, it stays unlisted: out of search, but anyone can open it by its link or your profile, add it to a set and use it in chat.',
      'Emotes that were rejected before are open again this way.',
      'Emotes that break the rules are still removed everywhere, and that lowers your upload standing.',
    ],
  },
  {
    id: '2026-12-31-codes-stack',
    date: '2026-12-31',
    title: 'Free days from codes add up',
    items: [
      'You can redeem a code for a free trial while you’re subscribed or have free time left. Its days come after the time you have.',
      'You confirm the checkout for each of these codes. Nothing is charged until all your free days are over.',
    ],
  },
  {
    id: '2026-12-31-cosmetics-right-away',
    date: '2026-12-31',
    title: 'New looks show in chat right away',
    items: [
      'When you subscribe, the badge, paint and name font you had picked before show in open chats at once.',
      'A login you disconnect stops showing your badge, paint and font right away.',
    ],
  },
  {
    id: '2026-12-31-fonts-in-activity',
    date: '2026-12-31',
    title: 'Name fonts in the activity',
    items: ['A profile’s activity now shows name font changes, each font’s name drawn in the font itself.', 'Names in the activity show only their role color, so the changes are easier to read.'],
  },
  {
    id: '2026-12-30-codes-held-for-you',
    date: '2026-12-30',
    title: 'More time to finish a code’s checkout',
    items: [
      'A code with a checkout now opens it in a new tab, while cyex.tv shows what is left to do. Your reward is added once you finish.',
      'The code stays yours for 2 hours, or until it runs out if that is sooner. Enter it again to reopen the checkout.',
      'If you don’t finish in time, it doesn’t count as used.',
      'A code works once per person, also if you make a new account with the same login.',
      'The page now says when a free trial ends by itself instead of renewing.',
    ],
  },
  {
    id: '2026-12-30-clearer-terms',
    date: '2026-12-30',
    title: 'Clearer terms and privacy policy',
    items: [
      'The privacy policy now says what our server logs, for how long, and why we may use your data.',
      'The terms now cover trials, codes, renewals and refunds in plain words, and who sells to you: Stripe for everything new, Polar only for subscriptions started there.',
    ],
  },
  {
    id: '2026-12-30-channel-counts',
    date: '2026-12-30',
    title: 'Truer channel numbers',
    items: ['The number of channels on an emote now counts someone on both Twitch and Kick once.'],
  },
  {
    id: '2026-12-29-standing-without-imports',
    date: '2026-12-29',
    title: 'Clearer upload standing',
    items: [
      'Imported emotes no longer add points to your upload standing, and points from earlier imports are gone. The number, the bar and the chart now all show the points that count.',
      'The chart shows many changes made close together as one dot that says how many there were.',
    ],
  },
  {
    id: '2026-12-29-shorter-badge-names',
    date: '2026-12-29',
    title: 'Shorter badge names',
    items: ['Badges no longer start with “cyex.tv” on this site, so their names are easier to read. In chat they keep their full name.'],
  },
  {
    id: '2026-12-29-big-sets-and-notices',
    date: '2026-12-29',
    title: 'Very big sets and clearer notices',
    items: [
      'Very big sets now open whole. Their emotes load bit by bit, so you can start looking right away.',
      'One run of a new animated emote can be up to 30 seconds long.',
      'Emotes you import from BTTV are looked at by a reviewer before they’re listed publicly.',
      'Your inbox now says more clearly when staff change something on your account, your sets or your emotes.',
      'The privacy policy says more exactly what is kept and who it goes to.',
    ],
  },
  {
    id: '2026-12-28-one-set-page',
    date: '2026-12-28',
    title: 'One page for your sets',
    items: [
      'A set now has one page for everything. Add emotes, Themes and Activity are tabs on it, and the old editor is gone.',
      'The new Edit button changes a set’s name, capacity and tags in one place.',
      'A small icon marks the emotes in your active set, wherever you see them.',
      'Signed out, Sign in now sits at the far right of the header, next to the theme switch.',
      'Fixed: cut-off tips in the shop, and wide emotes cut off under Name clashes.',
      'The privacy policy and terms now describe payments through Stripe.',
    ],
  },
  {
    id: '2026-12-28-stripe',
    date: '2026-12-28',
    title: 'Stripe payments, and 30 days free for moving',
    items: [
      'New payments now go through Stripe. Subscriptions paid through Polar keep renewing there until you move them.',
      'Move your subscription from Polar to Stripe and get 30 free days on top of the time you have. You’ll find it on your subscription page.',
      'The subscription page is tidier, and no longer says your subscription has ended while you have time from a code or an offer.',
      'Emptying your cart now sits next to checkout, and items in the cart have no dark box behind them.',
    ],
  },
  {
    id: '2026-12-28-bigger-badges',
    date: '2026-12-28',
    title: 'Bigger badge previews',
    items: [
      'Badges on your cosmetics page are shown larger, so the months are easier to tell apart.',
      'In windows like Send as a gift, the solid button now has the same outline as the ones beside it.',
      'The cyex deck side of that page now looks and works like the cyex.tv side.',
      'The platform label in the Active set window lines up with its title again.',
    ],
  },
  {
    id: '2026-12-27-month-ladder',
    date: '2026-12-27',
    title: 'A tidier month ladder',
    items: ['The month ladder on your subscription page shows just your step, the next one, and the days between them.'],
  },
  {
    id: '2026-12-27-small-fixes',
    date: '2026-12-27',
    title: 'Small fixes',
    items: [
      'The Chrome and Firefox buttons open the store in a new tab.',
      'The emote menu no longer shows two lines in a row.',
      'Tidier 3D art for Discord and the open API on the front page.',
    ],
  },
  {
    id: '2026-12-27-activity-badges',
    date: '2026-12-27',
    title: 'Badges in the activity',
    items: [
      'Activity lines now show a badge next to its name.',
      'Clicking a badge in the activity shows its preview in the middle again, at full size.',
    ],
  },
  {
    id: '2026-12-26-discord-role',
    date: '2026-12-26',
    title: 'A role for subscribers',
    items: [
      'Subscribers now get their own role in our Discord server, whether they paid, got a gift or used a code. Connect Discord under Account in your settings and join the server.',
    ],
  },
  {
    id: '2026-12-26-deck-badges-api',
    date: '2026-12-26',
    title: 'Deck badges in the API',
    items: [
      'Developers can now read cyex deck badges from the cyex.tv API, in the same form as cyex.tv badges: `GET /v1/deck/badges` for the badges and `GET /v1/deck/badges/users` for who shows them.',
      'The old address, `api.cyex.app/badges/v1`, keeps working for now.',
    ],
  },
  {
    id: '2026-12-26-developer-apps',
    date: '2026-12-26',
    title: 'Developer apps',
    items: ['If staff revoke an app you registered or remove one of its scopes, you now get a notification, and the app shows it in your settings.'],
  },
  {
    id: '2026-12-26-help',
    date: '2026-12-26',
    title: 'New help pages',
    items: [
      'Every question on the help page now has an article of its own that you can link to, many of them with pictures.',
      'Search the articles, or pick a topic or a tag.',
    ],
  },
  {
    id: '2026-12-26-small-fixes',
    date: '2026-12-26',
    title: 'Small fixes',
    items: [
      'After an upload you now land on the emote’s own page, where you can edit it, share it or add it to a set.',
      'In the upload form, a seasonal version is now a simple checkbox.',
      'When you pick a name font, your name now has the same size in all of them, about as large as in chat.',
      'Name fonts are now even: capitals, numbers and small letters are equally tall in all nine, on the site and in chat.',
      'The preview of a paint you upload now has the shape of your picture, so it no longer ends in empty gaps.',
      'Help is now a link at the top of every page, and each help article has a way back to all of them.',
    ],
  },
  {
    id: '2026-12-26-privacy',
    date: '2026-12-26',
    title: 'Privacy policy update',
    items: ['To stop people returning after a block, we now keep the IP addresses and a browser cookie of signed-in accounts for 90 days. The privacy policy has the details.'],
  },
  {
    id: '2026-12-25-avif',
    date: '2026-12-25',
    title: 'AVIF uploads',
    items: [
      'AVIF files, still and animated, can now be uploaded as they are for emotes, badges, paints and profile pictures.',
      'Animated paints load much faster: their larger sizes are now a fraction of the size. New paints get them a few minutes after the upload.',
    ],
  },
  {
    id: '2026-12-25-faster',
    date: '2026-12-25',
    title: 'A sharper logo and a faster site',
    items: [
      'The 3D logo on the front page is sharper on every screen, also when you zoom in.',
      'The site needs far less of your graphics card, so pages with 3D art scroll and respond faster.',
    ],
  },
  {
    id: '2026-12-25-name-fonts',
    date: '2026-12-25',
    title: 'Name fonts for subscribers',
    items: [
      'Subscribers can show their name in one of nine fonts. Pick yours on the Cosmetics tab of your profile; it goes with any paint.',
      'The cyex.tv extension and cyex deck will show them in chat in their next versions.',
      'All nine now sit level with ordinary text: their small letters are the same height.',
    ],
  },
  {
    id: '2026-12-25-small-fixes',
    date: '2026-12-25',
    title: 'Small fixes',
    items: ['The links at the bottom of the page are back on your own profile.'],
  },
  {
    id: '2026-12-24-crystal',
    date: '2026-12-24',
    title: 'A new look for the 3D art',
    items: ['The logo and the 3D objects across the site, including on your profile, are now cut from clear crystal that breaks the light into colours.'],
  },
  {
    id: '2026-12-24-small-fixes',
    date: '2026-12-24',
    title: 'Uploads, menus and privacy',
    items: [
      'Your name and the border of your picture now always follow your highest visible role with a color, right after a role changes.',
      'A channel set can now have themes: show the Christmas version of your emotes, or a look of your own, and switch back with one click. A season’s theme can follow its dates by itself.',
      'The upload form is tidier: explanations sit behind info icons, and a seasonal version has its own section.',
      'Clicking one of your uploads now opens the emote’s page. Use Edit emote there to change it.',
      'Clicking the ... button of an emote or a set a second time closes its menu.',
      'The privacy policy now lists everything the browser extension sends, and to whom.',
      'The Profile picture tab in Settings is now called Profile: it holds your profile picture and your offline screen.',
      'The terms and the privacy policy now cover offline screens.',
      'Dark Reader now leaves cyex.tv as it is, since the site has its own dark and light theme.',
    ],
  },
  {
    id: '2026-12-23-extension-stores',
    date: '2026-12-23',
    title: 'The extension is in the stores',
    items: ['Install the cyex.tv extension from the Chrome Web Store or Firefox Add-ons. The front page takes you straight there and shows the version each store has.'],
  },
  {
    id: '2026-12-23-cosmetic-count',
    date: '2026-12-23',
    title: 'Owner counts for one badge or paint',
    items: [
      'Developers can ask how many people own one badge or paint and how many wear it right now, for example for a chat bot: `GET /v1/cosmetics/{id}/counts`, or `cosmeticCount(id:)` in GraphQL.',
      'Owner counts now include people who have every badge and paint through their account.',
    ],
  },
  {
    id: '2026-12-23-unlisted-emotes',
    date: '2026-12-23',
    title: 'Unlisted emotes work for everyone',
    items: ['Unlisted emotes, including new uploads waiting for review, now show on their uploader’s profile. Anyone can open them by link and add them to a channel. They still don’t show up in search.'],
  },
  {
    id: '2026-12-23-sleeker-upload',
    date: '2026-12-23',
    title: 'Sleeker uploads and search',
    items: [
      'The upload window is tidier, and picking options, tags or a season no longer moves things around.',
      'Find the original of a seasonal emote by name, ID or link.',
      'After an upload, the emote’s page says it’s processing and shows the picture by itself once it’s ready. You can also copy the link to its public page there.',
      '“Channels you edit” in the search lists each account once. If you only edit certain sets, it shows which one, or how many.',
      'Changing a badge or paint for someone you edit asks with one small button.',
    ],
  },
  {
    id: '2026-12-23-emote-users',
    date: '2026-12-23',
    title: 'Each person once on emote pages',
    items: ['An emote’s page now lists everyone using it once, with a Twitch or Kick logo, or both, for where it’s active. Click a logo to open that channel.'],
  },
  {
    id: '2026-12-23-active-set-scope',
    date: '2026-12-23',
    title: 'More for apps and chat bots',
    items: [
      'Developer apps can ask for a new permission, `channels.active_set`, to choose which set is active in a channel you manage. It covers nothing else in the channel settings. Apps call the new `setActiveSet` mutation.',
      'Chat bots can ask whether someone may edit emotes in your channel, so your cyex.tv editors can use a bot’s commands. Apps need the new permission `editors.read` and the `channelEditAccess` query.',
      'After you approve an app with a code, you can close the page with one click.',
      'Registering or editing an app now opens in its own window in your account settings.',
    ],
  },
  {
    id: '2026-12-23-api-tokens',
    date: '2026-12-23',
    title: 'More control over API tokens',
    items: [
      'You can revoke your 3-day API token in your account settings.',
      'Need an API token that lasts longer, such as for a bot? Staff can now make one for you. It shows in your account settings with its expiry date, or that it has none, and you can revoke it at any time.',
    ],
  },
  {
    id: '2026-12-23-lookalikes',
    date: '2026-12-23',
    title: 'Better lookalike check',
    items: ['Uploading an emote with a lot of empty space no longer warns about unrelated emotes that are mostly empty too.'],
  },
  {
    id: '2026-12-23-emote-editor',
    date: '2026-12-23',
    title: 'More in the emote editor',
    items: [
      'Shapes, lines, arrows, and text can now be soft, see-through, and turned, and rectangles can have round corners. Click a drawing to change it at any time.',
      'For animated emotes, choose whether an edit changes every frame, this frame, or a range you select. Drawings, turning, flipping, and frame times all follow it.',
      'On phones, a tool’s settings now sit right under the picture.',
    ],
  },
  {
    id: '2026-12-23-sharper-emotes',
    date: '2026-12-23',
    title: 'Sharper emotes',
    items: [
      'Emotes uploaded at 256 px or taller now also come in a 256 px size, shown on the emote’s page and on sharp screens. Smaller uploads are never scaled up.',
      'Outlines no longer get a faint light rim when an emote is scaled down, and flat art such as logos keeps its exact colours. Emotes in chat stay the same size.',
      'Emotes you’ve already uploaded at that size or larger get it by themselves, so there’s no need to upload them again.',
    ],
  },
  {
    id: '2026-12-23-find-us',
    date: '2026-12-23',
    title: 'Where to find us',
    items: ['The front page now links to our X account, our Discord server and our code on GitHub.'],
  },
  {
    id: '2026-12-23-all-cosmetics',
    date: '2026-12-23',
    title: 'Every badge and paint in the API',
    items: [
      '`GET /v1/cosmetics` (and GraphQL `cosmetics`) now lists every badge and paint, also those nobody has yet and that aren’t for sale. `GET /v1/cosmetics/counts` does the same.',
      'The `cosmetics` socket topic and webhooks send `cosmetic.created` as soon as a badge or paint is made. `cosmetic.released` still follows once, the first time someone gets it or it goes on sale.',
    ],
  },
  {
    id: '2026-12-22-introspection',
    date: '2026-12-22',
    title: 'Load the API schema in your tools',
    items: [
      'Postman, Insomnia, Altair, GraphQL Code Generator and other tools can now load the full GraphQL schema from the endpoint. Their introspection query used to stop at the depth limit.',
    ],
  },
  {
    id: '2026-12-22-user-graph',
    date: '2026-12-22',
    title: 'One query for everything about a user',
    items: [
      'GraphQL now has `user(id)`, `userByConnection(platform, id)` and `me { user }`: get an account once and pick any of its fields, such as `displayName`, `connections`, `roles`, `badge`, `subscription`, `activity` and `listedSets`, instead of sending a query for each.',
      'Fields that only the account itself or staff may read stay that way: anyone else gets `null` for them with the usual error, and the rest of the answer still comes back.',
      'The old per-account queries keep working until 2027/12/22, but the docs no longer show them. The guide “Users: user, userByConnection and me” on the developers page shows the new way.',
    ],
  },
  {
    id: '2026-12-22-link-days-per-platform',
    date: '2026-12-22',
    title: 'Free days for each platform you link',
    items: ['Linking another platform now gives its free days once for each platform you add, so linking Kick and later Discord thanks you twice. Relinking the same platform gives nothing more.'],
  },
  {
    id: '2026-12-22-trial-after-current-time',
    date: '2026-12-22',
    title: 'Free trials start after the time you have',
    items: ['Claiming a free trial while your subscription time is still running no longer uses up that time: the trial starts when it ends, and the first charge comes after both.'],
  },
  {
    id: '2026-12-22-developer-apps',
    date: '2026-12-22',
    title: 'Register your own apps and sign in with a code',
    items: [
      'Developers can register up to 5 apps in Settings → Account → Developers and get a client ID. People who sign in to your app see your name and that it isn’t made by cyex.tv.',
      'Apps with no browser, such as bots and command-line tools, can sign in with a device code: the app shows a code and you enter it at cyex.tv/activate.',
      'Apps on a website can register an https redirect address and sign people in from there, with the same consent screen.',
      'The new guide “Sign in with a device code” on the developers page walks through it.',
    ],
  },
  {
    id: '2026-12-22-user-by-connection',
    date: '2026-12-22',
    title: 'Find an account by its platform ID',
    items: [
      '`GET /v1/users/{platform}/{id}` (and GraphQL `accountByConnection`) returns the cyex.tv account behind a Twitch, Kick or Discord user ID: its profile, badge and paint, public roles, linked platforms and set IDs. `POST /v1/users/lookup` does up to 100 at once. Deleted and blocked accounts are never returned.',
    ],
  },
  {
    id: '2026-12-22-sub-age',
    date: '2026-12-22',
    title: 'Sub age for developers',
    items: [
      '`GET /v1/accounts/{id}/subscription` (and GraphQL `subscriptionAge`) tells whether someone is subscribed, since when, for how many days in a row and in total, and who gifted the time running now, unless the gift was anonymous.',
    ],
  },
  {
    id: '2026-12-22-cosmetic-counts-and-announcements',
    date: '2026-12-22',
    title: 'Cosmetic counts and new-cosmetic announcements for developers',
    items: [
      '`GET /v1/cosmetics/counts` (and GraphQL `cosmeticCounts`) tells how many people own each badge and paint, and how many show it in chat now.',
      'A new `cosmetic.released` event on the `cosmetics` socket topic and on webhooks fires once when a badge or paint comes out, so sites and chat bots can announce it right away.',
      'The API docs now match the cyex docs layout: a compact index, and each request and response in its own box beside the text.',
    ],
  },
  {
    id: '2026-12-22-link-thank-you',
    date: '2026-12-22',
    title: '14 free days for linking another platform',
    items: [
      'Link Twitch, Kick or Discord to your account and get 14 days of everything a subscription gives, as a thank-you. No card, nothing renews, and the days add to any time you already have.',
      'Once per account, for a login that was never linked to cyex.tv before.',
      'The privacy policy now says we keep a hash of each linked login for this.',
    ],
  },
  {
    id: '2026-12-22-import-thank-you',
    date: '2026-12-22',
    title: 'Free days for importing your emotes',
    items: [
      'When a campaign is running, importing your emotes adds its free subscription days to your account right away, as a thank-you. No card, no checkout, nothing renews.',
      'Had a subscription or a trial before? You still get them, once per campaign.',
    ],
  },
  {
    id: '2026-12-21-smoother-previews',
    date: '2026-12-21',
    title: 'Smoother link previews',
    items: [
      'Animated badges, paints and emotes in Discord previews can now play at up to 50 frames per second. Larger animations use fewer frames to keep previews small.',
    ],
  },
  {
    id: '2026-12-21-profile-motion',
    date: '2026-12-21',
    title: 'Profile banners',
    items: [
      'The logo turns once a minute and stays still with reduced motion on.',
      'Four white frames and two blue ones float around it and bounce when their edges meet.',
    ],
  },
  {
    id: '2026-12-21-link-previews',
    date: '2026-12-21',
    title: 'Profile and emote previews',
    items: [
      'Discord cards show your avatar, badge, connected accounts and a swatch with your paint name. Emote cards show the creator and upload date.',
      'The details appear once, inside the image.',
      'Counts are snapshots. Open the link for the latest numbers.',
    ],
  },
  {
    id: '2026-12-21-active-channels',
    date: '2026-12-21',
    title: 'The right channels on your profile',
    items: [
      'Active emotes now shows only your linked Twitch and Kick channels, each with its own logo. Discord still works for sign-in.',
    ],
  },
  {
    id: '2026-12-21-channel-estimates',
    date: '2026-12-21',
    title: 'How often chat uses your emotes',
    items: [
      'Under Emote usage on your dashboard, compare the last 7 or 30 days of channel estimates with what the cyexTV extension counted in this browser.',
      'One volunteer at a time counts your active cyexTV channel emotes in live chat. Another can take over when they leave. Gaps in coverage, chat filters and late reports can affect the totals.',
      'To help, turn on Help count channel emotes in the extension under Emotes. Reports contain emote counts without chat text or viewer names.',
    ],
  },
  {
    id: '2026-12-21-page-artwork',
    date: '2026-12-21',
    title: 'A little motion on the page',
    items: [
      'Particles drift across the background, and a floating 3D logo lights up profile and settings banners. The artwork stays still if you have reduced motion turned on.',
    ],
  },
  {
    id: '2026-12-20-channel-dashboard',
    date: '2026-12-20',
    title: 'Your channel dashboard',
    items: [
      'Settings now opens on your dashboard, where you can see which emote sets are active and how much room each has left.',
      'Twitch and Kick share one set by default. Choose Per platform to use a different set on each. You can switch sets from your profile too.',
      'You can start a seasonal set early or switch back without changing the schedule. Your choice lasts until the next scheduled start.',
    ],
  },
  {
    id: '2026-12-20-set-activity',
    date: '2026-12-20',
    title: 'See what changed in a set and roll it back',
    items: [
      'Open Activity in a set to see the last 100 actions. Edits of the same kind by the same person within ten minutes appear together. Expand a group to see each change.',
      'We save a snapshot at midnight CET and keep the last seven. Times appear in your time zone. Preview which emotes will be added or removed before you restore the set.',
    ],
  },
  {
    id: '2026-12-20-emote-names',
    date: '2026-12-20',
    title: 'When two emotes have the same name',
    items: [
      'If a name is taken in your set, you can replace the old emote or rename either one to keep both.',
    ],
  },
  {
    id: '2026-12-20-header-search',
    date: '2026-12-20',
    title: 'Search without losing your place',
    items: [
      'Typing in the header search box no longer nudges the page up with each letter.',
    ],
  },
  {
    id: '2026-12-17-site-news',
    date: '2026-12-17',
    title: 'Site news as pop-ups and in your inbox',
    items: [
      'News from the cyex.tv team can now show as a pop-up when you open the site, one at a time. Close it with the x, Escape or Got it and it stays closed, even when you are signed out, until its text changes.',
      'The same news can also arrive in your inbox. Turn it off under Settings, Notifications, Site news.',
      'The line under the header remembers it was closed the same way: a new text shows it again.',
    ],
  },
  {
    id: '2026-12-17-shop-notices',
    date: '2026-12-17',
    title: 'Shop news and pauses',
    items: [
      'The shop can show a short note at the top with news about it. Close it with × and it stays closed on this device until the note changes.',
      'When the shop is paused, a notice at the top says so and Buy, Gift, Add to cart and Checkout are off until it opens again. Your cart is kept, and subscriptions and redeem codes keep working.',
    ],
  },
  {
    id: '2026-12-17-popup-fit',
    date: '2026-12-17',
    title: 'Pop-ups fit a smaller window',
    items: [
      'A pop-up that is open while you turn your phone or make the window narrower now shrinks with it, so its close button stays in reach.',
    ],
  },
  {
    id: '2026-12-17-editor-permissions',
    date: '2026-12-17',
    title: 'Clearer editor permissions',
    items: [
      'The editor permissions window is easier to read: each permission says in a line what it allows, and the help mark next to it explains the exact rule.',
      'The billing permissions now work: Manage subscription lets an editor see, cancel, resume and change your subscription, and with Manage payment methods too they can also open the payment portal or start a subscription for you.',
    ],
  },
  {
    id: '2026-12-15-shop-cart',
    date: '2026-12-15',
    title: 'A cart in the shop',
    items: [
      'Pick as many items as you like with the cart button on a card or an item, then pay for all of them at once from the Cart button at the top of the shop. Buy still pays for one item straight away.',
      'The cart is kept on this device for your account, up to 25 items in one currency. Items that sold out, are no longer on sale or that you already own are marked and left out of the total.',
      'Your orders list the items of a cart order under it.',
      'The cart can hold gifts for other people too: in the gift dialog, pick who gets it and choose Add to cart. The same item can go to several people, and the cart shows who each one is for. Gifts they already own, or for someone who can’t receive gifts, are marked and left out.',
    ],
  },
  {
    id: '2026-12-15-account-in-settings',
    date: '2026-12-15',
    title: 'Account moves back to settings, all connections show on profiles',
    items: [
      'Your account page (display name, connections, sign out everywhere, API token, developer keys, your data) is now a tab in Settings. Old links to it still work.',
      'A profile’s Connections list now shows every linked connection, Discord too. Discord shows its name only, with no link.',
    ],
  },
  {
    id: '2026-12-14-visitor-count',
    date: '2026-12-14',
    title: 'Privacy policy: daily visitor count',
    items: [
      'The website now counts how many people visit each day, without cookies: only the daily total is kept. The privacy policy says how.',
    ],
  },
  {
    id: '2026-12-12-emote-aliases',
    date: '2026-12-12',
    title: 'Emotes under a name of your own',
    items: [
      'The same emote can be in one set several times under different names, and each name takes a slot.',
      'Names in a set, one dialog wherever you add emotes, lists every name an emote has in that set. Rename or remove each one in place, or add another name; the original name is marked.',
      'Adding with one click still uses the emote’s own name. If that name is taken in the set, Add under another name opens the same dialog.',
      'In the set editor the pencil on an emote opens its names, and an emote under another name shows which emote it is.',
      "Emote names can use letters of any language, digits, the hyphen, the exclamation mark and _ . : ; ? ' ( ) < > = + * & # ^ ~. Spaces, emoji and other symbols can’t be used.",
      'Zero-width now always follows the emote itself: it is set when the emote is uploaded or edited, the same in every set.',
    ],
  },
  {
    id: '2026-12-12-protected-sets',
    date: '2026-12-12',
    title: 'Your own sets stay put',
    items: [
      'The set named after you, made when you signed up, can no longer be deleted. You can still rename it.',
      'Your Personal set can be neither renamed nor deleted.',
      'The guidelines now say how many points each imported emote adds to your upload standing.',
    ],
  },
  {
    id: '2026-12-11-deck-download',
    date: '2026-12-11',
    title: 'Download cyex deck, and smaller fixes',
    items: [
      'Downloads has a Download for Windows button for cyex deck, which now has cyex.tv built in: emotes, badges and paints.',
      'The front page shows personal emotes and emote modifiers.',
      'Redeeming a code now says what went wrong: an invalid code, one that was already used, too many tries, or a reached limit.',
      'Active emotes has the same emote icon as in cyex deck, and the schedule dialog fits all seven days on one line.',
    ],
  },
  {
    id: '2026-12-11-deck-sign-in',
    date: '2026-12-11',
    title: 'Deck sign-in and name clashes',
    items: [
      'Signing in to cyex deck with your cyex.tv account can now start a campaign, such as a free trial, once for your account.',
      'A set you can edit has a new Name clashes panel: press Check names to see which of its names the channel also uses on 7TV, BTTV or FFZ, so one word never means two emotes.',
    ],
  },
  {
    id: '2026-12-11-deck-cosmetics',
    date: '2026-12-11',
    title: 'Your cyex deck badges on cyex.tv',
    items: [
      'The Cosmetics tab has a cyex.tv | cyex deck switch: pick the cyex deck badge your Twitch account wears, right here.',
      'Both badges show in chat together: your cyex.tv badge, then your cyex deck badge.',
    ],
  },
  {
    id: '2026-12-11-discord-sign-in',
    date: '2026-12-11',
    title: 'A new way to sign in',
    items: [
      'You can now sign in with Discord, next to Twitch and Kick, or connect it to your account in Account settings.',
      'Discord is only a way to sign in: it has no channel here, and your Discord name never shows on your public profile.',
    ],
  },
  {
    id: '2026-12-11-set-schedules',
    date: '2026-12-11',
    title: 'Set schedules',
    items: [
      'Your channel can switch its active set by itself: once (a subathon weekend) or every week (a night set from 23:00 to 07:00), in your time zone.',
      'When a schedule ends, the channel goes back to the set you picked. Picking a set by hand during a schedule wins until the next one starts.',
      'Find it on Channels, under the active set.',
    ],
  },
  {
    id: '2026-12-11-duplicate-check',
    date: '2026-12-11',
    title: 'Duplicate check',
    items: [
      'Uploading a picture someone else already has as an emote is turned down, and points you to it.',
      'A picture that looks 90% or more like an existing emote now asks first: it shows up to 3 matches, and Upload anyway goes ahead.',
      'Your own emotes and seasonal versions of the same emote never count.',
    ],
  },
  {
    id: '2026-12-11-emote-modifiers',
    date: '2026-12-11',
    title: 'Emote modifiers',
    items: [
      'Add a plus and a short code after an emote’s name to change how it shows: KEKW+w is twice as wide, KEKW+f flips it, KEKW+s spins. Up to three stack.',
      'Help has the full list of codes, with an example of each.',
      'Under Channels, pick which ones your chat shows: all, only the still ones, or none.',
    ],
  },
  {
    id: '2026-12-10-subscription-days',
    date: '2026-12-10',
    title: 'Subscription page',
    items: [
      'The month ladder counts the days to your next step, and says when its cosmetics arrive, in your own time.',
      'Shop items show your own look: a badge on your name in the paint you wear, or your role colour.',
      'Sale end times in the shop are in your own time zone.',
      'Calmer artwork: no glow behind the 3D pieces, which also fixes lines that showed through them.',
    ],
  },
  {
    id: '2026-12-10-shop-redesign',
    date: '2026-12-10',
    title: 'A new shop',
    items: [
      'Every badge and paint shows large on its own, then on your name, in the theme you’re using, with Buy and Gift right on its card.',
      'Buy takes you straight to the payment. Gift asks who it’s for: search by name or login and pick them.',
      'Opening an item shows what it holds by name, with Buy and Gift always in view, no scrolling.',
      'The subscription leads the page, under a shorter title.',
    ],
  },
  {
    id: '2026-12-09-link-previews',
    date: '2026-12-09',
    title: 'Clearer link previews',
    items: [
      'Links to emotes, sets, profiles and channels show their facts one per line in Discord: channels, upload day, status, tags.',
      'The uploader or owner shows above the title and links to their profile; profiles and channels link to the Twitch or Kick channel.',
      'Profile links show a preview in Discord again.',
    ],
  },
  {
    id: '2026-12-09-seasonal-from-edit',
    date: '2026-12-09',
    title: 'Seasonal versions when editing an emote',
    items: [
      'Edit emote has a Seasonal version part: pick the season and the original, and the link goes to review.',
      'The More menu on an emote page is shorter: Copy emote ID and Copy name are gone. Copy link is still there.',
    ],
  },
  {
    id: '2026-12-09-seasonal-emotes',
    date: '2026-12-09',
    title: 'Seasonal versions of emotes',
    items: [
      'An emote can now have holiday versions, like a Christmas or Halloween one. They show in the new Seasonal tab on its page.',
      'Upload a picture as the seasonal version of an emote, or suggest one that is already on cyex.tv from the Seasonal tab. Your account needs to be 14 days old and in good standing.',
      'A moderator checks every seasonal version by hand. If one isn’t accepted, your emote stays as it is and your standing is not affected.',
      'Spot a wrong seasonal version? Report it from its tile.',
    ],
  },
  {
    id: '2026-12-09-pause-emotes',
    date: '2026-12-09',
    title: 'Pause animated emotes, and a random pick',
    items: [
      'Settings → Appearance → Motion can pause animated emotes: they stay still until you hover or focus them.',
      'The shuffle button on the emote search opens a random emote.',
      'Set pages show how long ago each emote was added when you hover it.',
      'The docs have a short guide for chat bot commands.',
      'Activity reads more casually and names who made each change, like “Changed paint from Sample Sunset to Sample Aurora by lumen_fox”, and the paint or badge names open a preview.',
      'Pages for emotes, sets, events and users that don’t exist now show a proper not-found page.',
      'The Shop link is in the header when you are signed out too, and menus share one size everywhere.',
    ],
  },
  {
    id: '2026-12-09-polish',
    date: '2026-12-09',
    title: 'Sorting, copying and a lot of polish',
    items: [
      'Sort a set’s emotes by name or by when they were added, on the set page and in the set editor. It only changes what you see, never the set.',
      'Copy an emote’s ID or name, or a set’s ID, from their menus. On an emote page, C copies its link.',
      'Removing an emote from a set offers Undo, and renaming a set shows the new name everywhere straight away.',
      'Upload asks before Discard clears your form, and says when a picture is so small it will look soft.',
      'The redeem page says what is wrong with a code (too short, too long, or the wrong characters) and accepts full-width letters.',
      'Name fields say when you reach their character limit, and the emote edit page warns before you leave with unsaved changes.',
      'Buttons beside a field are the same height as the field, and controls on touch screens are easier to hit.',
      'On a phone, the picked sort option is easier to see, and profile tabs stay where you scroll them.',
    ],
  },
  {
    id: '2026-12-08-bug-reports',
    date: '2026-12-08',
    title: 'Report a bug',
    items: ['Found something broken? The bug button in the header sends a short report with the page you were on, once every 10 minutes.'],
  },
  {
    id: '2026-12-08-subscriber-months',
    date: '2026-12-08',
    title: 'Month badges from day one',
    items: [
      'Your 1 month subscriber badge comes the moment you subscribe, the 2 months one when your first month is up, and so on.',
    ],
  },
  {
    id: '2026-12-08-link-previews',
    date: '2026-12-08',
    title: 'Better link previews',
    items: [
      'Emote links show the emote big, moving if it moves, with who uploaded it, when, whether it’s approved and how many channels use it.',
      'Set links show their first emotes moving, and profile links show the badge and paint someone wears, on every profile tab.',
      'More → Copy image link copies the emote’s own file at any size, so a link pasted in Discord shows just the emote.',
      'Redeem links no longer show a preview, so a shared code isn’t shown off.',
    ],
  },
  {
    id: '2026-12-08-subscription-cosmetics',
    date: '2026-12-08',
    title: 'Subscription page cosmetics',
    items: [
      'Click a badge or paint on the subscription page to see it large, on your own name.',
      'This month’s cosmetics lists the month’s paints; your month badge now sits in the ladder, beside the step it comes from.',
      'The month ladder runs the full width: what you have now, how far you are, and what the next step adds.',
      'Badge and paint previews open without bouncing.',
      'A cleaner code box on the redeem page, and the shop’s gift box has its ribbon all the way round.',
      'The 3D pieces on the redeem and subscription pages now move on their own instead of in step.',
      'Redeem links with a code in them load again instead of stopping on a grey ticket.',
    ],
  },
  {
    id: '2026-12-08-codes',
    date: '2026-12-08',
    title: 'Shareable codes',
    items: [
      'Redeem codes are shorter and in one piece, without dashes. Older codes still work.',
      'A /redeem?code= link fills in the code for you; nothing is redeemed until you press Redeem.',
      'Picking a badge no longer takes off your paint, and picking a paint no longer takes off your badge.',
      'Each profile tab has its own address, like /users/<id>/sets, so you can link straight to it. Old links still work.',
    ],
  },
  {
    id: '2026-12-07-profile-cosmetics',
    date: '2026-12-07',
    title: 'See every badge someone owns',
    items: [
      'A profile’s Cosmetics tab lists every badge and paint the account owns, not just the ones it wears.',
      'Emotes in a set show who added them.',
      'The Subscription, Shop and Redeem pages have a new look, and the subscriber ladder shows the step you have and the next one.',
      'Your Subscriber role and name colour show as soon as a subscription or trial starts.',
      'Long badge names wrap to a second line instead of being cut off.',
      'Emotes can now be up to 8 times as tall as they are wide (it was 3), and tall emotes stay inside their tiles when importing.',
    ],
  },
  {
    id: '2026-12-05-richer-cosmetics',
    date: '2026-12-05',
    title: 'Richer animated badges and paints',
    items: [
      'Animated badges and paints can be longer and smoother, and still load light.',
      'Subscribing unlocks more emote slots: 50 more for every month, up to 2.500.',
    ],
  },
  {
    id: '2026-12-03-drops-and-trial',
    date: '2026-12-03',
    title: 'Subscriber drops and a free first month',
    items: [
      'Subscribers get timed drops: badges and paints given out for a limited time.',
      'Bring your emotes over with the importer and your first month of subscription can be on us.',
      'Switch between monthly and yearly, starting at your next renewal.',
      'Badge and paint previews open larger, and holding a tile no longer puts it on.',
      'A new look for the written logo.',
    ],
  },
  {
    id: '2026-11-30-subscriptions',
    date: '2026-11-30',
    title: 'Subscriptions are here',
    items: [
      'Subscribe monthly or yearly from the new subscription page, or gift a subscription to someone else.',
      'Subscribers earn badges and paints for the months they’ve subscribed and can upload their own profile picture.',
      'Preview a badge or paint before you wear it.',
      'Codes that include subscription days start a free trial.',
      'Profile pictures can be reported, and a removed picture can’t be uploaded again.',
    ],
  },
  {
    id: '2026-11-27-faster-pages',
    date: '2026-11-27',
    title: 'Faster pages and a better profile',
    items: [
      'Pages show up faster, and still emotes load in a smaller format where one exists.',
      'Animated WebP emotes no longer leave ghost trails between frames.',
      'Profiles get an Active tab with the emotes a channel uses, and a set picker.',
      'Activate a set in a channel from any account you manage.',
      'Importing emotes fits on one screen, and every emote grid uses the same cards.',
      'Slimmer scroll bars in the page’s own colours.',
    ],
  },
  {
    id: '2026-11-22-owner-only-transfers',
    date: '2026-11-22',
    title: 'Only emote owners can transfer emotes',
    items: [
      'Account editors can no longer request to transfer your emotes to another account. Only you can transfer your emotes, from the emote’s edit page.',
      'Open requests were withdrawn, and both you and the editor who asked were notified. The Transfer permission has been removed from editor permissions.',
    ],
  },
  {
    id: '2026-11-21-snowflake-ids',
    date: '2026-11-21',
    title: 'New IDs for emotes, accounts, and sets',
    items: [
      'Emotes, accounts, and sets now use numeric Snowflake IDs (for example, cyex.tv/emotes/115016040710148613). Older links with alphanumeric IDs redirect automatically.',
      'For apps and bots using the API: legacy ULIDs are still accepted as input until further notice, while responses return the new Snowflake IDs. Always store IDs as strings, never as numbers. See the IDs section on the Developers page for details.',
    ],
  },
  {
    id: '2026-11-20-shop-only',
    date: '2026-11-20',
    title: 'Badges and paints are in the shop',
    items: [
      'Replaced the cosmetics gallery with the shop, where available badges and paints now live.',
      'Staff with user management access now see an Open in admin button at the bottom of user profiles.',
    ],
  },
  {
    id: '2026-11-20-same-file',
    date: '2026-11-20',
    title: 'Duplicate upload detection and a faster review queue',
    items: [
      'If you select a file that already exists as a public emote, the upload form links to the existing emote and its creator. You can add that one to your sets instead, or continue uploading yours.',
    ],
  },
  {
    id: '2026-11-20-small-touches',
    date: '2026-11-20',
    title: 'Chat preview for sets, recent searches, and more',
    items: [
      'Set pages now include a Twitch and Kick chat preview showing wide emotes, zero-width overlays, and the owner’s name paint.',
      'Emote pages now display the file size beneath each resolution.',
      'Set cards now display capacity with a progress bar and count (for example, “24 / 1.000”).',
      'Search now remembers your last five queries on this device, with an option to clear them.',
      'The Help page now highlights popular questions and displays live service status.',
    ],
  },
  {
    id: '2026-11-20-announcements-notifications-collection',
    date: '2026-11-20',
    title: 'Announcements, notification settings, and your collection',
    items: [
      'News, maintenance notices, and events now appear as a banner below the header. Dismiss it with × to keep it hidden on that device until a new announcement is posted.',
      'Added a Notifications page in Settings where you can choose which notification types to receive and which appear as pop-ups while browsing cyex.tv. Disabled types aren’t stored and won’t appear later.',
      'Added filters to your notifications page for uploads, transfers, editors, and cosmetics.',
      'Profiles can now display an optional Collection tab showing your badges and paints rendered on your username, along with when you received each item and its source (shop, code, event, or staff). It’s hidden until you enable it in Settings → Account or on the tab itself, and never reveals who gifted an item or what it cost.',
    ],
  },
  {
    id: '2026-11-20-shortcuts-previews',
    date: '2026-11-20',
    title: 'Keyboard shortcuts, link previews, and this changelog',
    items: [
      'Press ? on any page to view its keyboard shortcuts, or open Keyboard shortcuts from the footer.',
      'A link to an emote, set, profile, or channel shows a preview in Discord, X, and other apps: the emote itself, the set’s first emotes, or the avatar.',
      'When a set is selected on the Emotes tab, emotes already in it show an In set mark.',
      'Your unlisted and private emotes now display their visibility status on their tiles, visible only to you.',
      'Launched this changelog. A dot on your account menu indicates new updates.',
    ],
  },
  {
    id: '2026-11-20-fixes',
    date: '2026-11-20',
    title: 'Faster large sets, search fixes, and many small fixes',
    items: [
      'Sets with 1.000 emotes now load roughly twice as fast: the set editor loads 120 emotes at a time while filtering still searches the entire set.',
      'Add emotes in the set editor now supports Load more and displays how many results are shown.',
      'Answered, withdrawn, or expired emote transfer requests now say so in notifications instead of continuing to offer Accept.',
      'Search while typing leaves out unlisted emotes, as it always should have.',
      'Reduced motion now respects Settings → Appearance across the entire site, including the review queue and search.',
      'Shipped a round of fixes across uploading, the upload dialog, set visibility, profiles, and account pages.',
    ],
  },
  {
    id: '2026-11-19-select-editors',
    date: '2026-11-19',
    title: 'Multi-select, editor uploads, and a unified emote page',
    items: [
      'Right-click any emote (or use its ⋯ menu) to add it to your set, open it in a new tab, copy its link, or start selecting.',
      'Select up to 100 emotes and add them to a set at once, or drag across the grid to select multiple emotes.',
      'Trending now shows each emote’s rank, and animated emotes play as you browse.',
      'Redesigned the emote page into a single card with tabs for Channels, Activity, and More by the same creator.',
      'Your profile now acts as your dashboard for emotes, sets, cosmetics, and activity, with filters and dates.',
      'Trusted editors can now upload, manage, and request emote transfers for you. Transfer requests wait for your approval.',
      'Badge uploads and custom paints created in the paint studio now work end to end.',
      'A new front page, with the cyex mark in 3D.',
    ],
  },
  {
    id: '2026-11-18-shop-sets',
    date: '2026-11-18',
    title: 'Shop, public sets, and profiles',
    items: [
      'Launched the shop with chat badges, name paints, and code redemption.',
      'Sets now have shareable pages that anyone with the link can open or clone into their own sets.',
      'Profiles display a creator’s emotes, sets, badges, and paints, and users are now searchable by name.',
      'Added an activity feed to every emote tracking uploads, approvals, and channel additions.',
      'Settings → Account now lists active sessions and lets you export your data or delete your account.',
    ],
  },
  {
    id: '2026-11-17-first-site',
    date: '2026-11-17',
    title: 'First release of cyex.tv',
    items: [
      'Browse and search emotes, upload your own, and add them to your channel’s set for Twitch and Kick.',
      'Chat badges and name paints rendered live by the cyex.tv extension.',
      'Add editors to help with your sets, with the permissions you choose.',
      'Public API with read endpoints for chat clients, GraphQL, and live events, documented under Developers.',
    ],
  },
];

/** The newest entry: what the "What's new" dot compares with. */
export const LATEST = ENTRIES[0];

/** `2026-11-20` → `2026/11/20` (cyex dates). */
export function shownDate(date: string): string {
  return date.replaceAll('-', '/');
}

/** Entries grouped by day, newest first, for the index. */
export function byDay(entries: Entry[] = ENTRIES): { date: string; entries: Entry[] }[] {
  const out: { date: string; entries: Entry[] }[] = [];
  for (const e of entries) {
    const last = out.at(-1);
    if (last?.date === e.date) last.entries.push(e);
    else out.push({ date: e.date, entries: [e] });
  }
  return out;
}
