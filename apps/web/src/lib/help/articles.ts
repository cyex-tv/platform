// The help articles, as data: /help searches and lists them, /help/<id> shows one. Whoever adds or
// changes a feature updates its article (and the changelog) in the same change. An id is an address
// people share: don't rename one. `tags` show on the page and filter the list; `also` holds the other
// words people type for the same thing, for the search only. Text format: ./text.ts. Emote slot
// numbers are written {slots.base}, {slots.step} and {slots.max}: staff can change them (ADR 0103).
import { DEFAULT_SLOTS, fillSlots, type SlotRules } from '$lib/sets/slots';
import { blocks, plain, type Block } from './text';

/** Where people write for help. The other two are for takedowns and for privacy requests. */
export const SUPPORT = 'support@cyex.tv';

export interface Article {
  id: string;
  title: string;
  group: string;
  tags: string[];
  /** Other words for the same thing, lowercase, for the search. */
  also: string;
  body: Block[];
  /** The body as lowercase text, what the search looks in last. */
  text: string;
}

export interface HelpGroup {
  id: string;
  title: string;
  articles: Article[];
}

function group(id: string, title: string, items: [id: string, title: string, tags: string[], also: string, body: string][]): HelpGroup {
  return {
    id,
    title,
    articles: items.map(([aid, t, tags, also, text]) => {
      const body = blocks(text);
      return { id: aid, title: t, group: id, tags, also, body, text: fillSlots(plain(body), DEFAULT_SLOTS).toLowerCase() };
    }),
  };
}

export const HELP: HelpGroup[] = [
  group('getting-started', 'Getting started', [
    ['what-is-cyex-tv', 'What is cyex.tv?', ['start', 'twitch', 'kick', 'emotes'], 'about platform 7tv bttv ffz alternative open source',
`An independent, open-source emote and chat cosmetics platform for Twitch and Kick. Upload emotes, organize them into sets, and activate a set on your channel. Anyone using the cyex.tv browser extension (or a supported chat client) sees them live in chat.`],
    ['first-steps', 'How do I set up emotes for my channel?', ['start', 'emotes', 'sets', 'channel', 'extension'], 'setup begin beginner tutorial guide new',
`1. [Sign in](/signin) with the Twitch or Kick account your channel is on. You start with an emote set.
2. Find emotes with [search](/search) and select Add to set, or upload your own with Upload in the header. If your emotes are already on 7TV, BTTV or FFZ, you can [import them](/help/import-emotes).
3. Open your [Channel dashboard](/me/settings/dashboard) and pick the set under Active sets.
4. [Install the browser extension](/help/get-the-extension) and open your chat. Your viewers need it too, or another chat client that supports cyex.tv.

Later changes to the set show in chat within seconds.`],
    ['do-i-need-an-account', 'Do I need an account?', ['account', 'sign-in', 'start'], 'register sign up login',
`No. [Browsing emotes](/search), emote pages, sets, and profiles are public. You only need an account to upload emotes, manage sets, equip cosmetics, or configure your channel.`],
    ['how-do-i-sign-in', 'How do I sign in?', ['sign-in', 'account', 'twitch', 'kick', 'discord'], 'login log in register password email',
`[Sign in](/signin) with Twitch, Kick or Discord. cyex.tv never sees your password, doesn’t store your email address, and doesn’t keep platform access tokens after sign-in. You can link more than one to the same account under [Account](/me/settings/account).`],
    ['discord-sign-in', 'What is Discord sign-in for?', ['discord', 'sign-in', 'privacy'], 'login',
`For signing in, and for the [subscriber role](/help/discord-role) in our Discord server. Discord doesn’t give you a channel, sets or emotes on cyex.tv, and cyex.tv only reads your Discord ID, name and avatar, never your email or the servers you are in. A connected Discord shows under Connections on your profile, with its name and user ID. Search never finds you by it, but anyone who has your Discord user ID can look up your cyex.tv account and the Twitch and Kick names linked to it.`],
    ['what-does-it-cost', 'Does it cost anything?', ['cost', 'shop', 'subscription'], 'price free money pay paid',
`No. Uploading emotes, creating sets, and using them on your channel are free.

Two things are optional and paid: badges and name paints in the [shop](/shop), and a [subscription](/help/subscription) with more emote slots, a custom profile picture and more. Neither is needed to use emotes.`],
    ['kick-support', 'Does everything work on Kick too?', ['kick', 'channel', 'extension'], 'platform streaming',
`Yes. Sign in with Kick, pick an active set for your Kick channel on the [Channel dashboard](/me/settings/dashboard), and the extension shows emotes, badges and name paints in Kick chat as it does on Twitch.

If you stream on both, link both accounts under [Account](/me/settings/account). You can use one set for all channels or a different set per platform.`],
  ]),
  group('extension', 'Browser extension', [
    ['get-the-extension', 'Where do I get the extension?', ['extension', 'install', 'chrome', 'firefox'], 'download edge brave opera store addon add-on',
`From the [Chrome Web Store](https://chromewebstore.google.com/detail/cyextv/eaolhlilodknkmbjjfhnmbfhigbnamen) or [Firefox Add-ons](https://addons.mozilla.org/firefox/addon/cyex-tv/). Edge, Brave, Opera and other Chromium browsers use the Chrome Web Store too. The store keeps it up to date for you.`],
    ['which-browsers', 'Which browsers does it work in?', ['extension', 'install', 'chrome', 'firefox', 'mobile'], 'safari phone android iphone ios edge brave opera',
`Desktop Chrome, Edge, Brave, Opera, other Chromium browsers, and Firefox. Mobile browsers don’t support the extension.`],
    ['favorite-emotes', 'How do I keep my favorite emotes in the extension?', ['emotes', 'favorites', 'extension', 'account', 'sync', 'privacy'], 'favourite favourites save star lost cleared reinstall another browser device',
`The extension keeps your favorite emotes in your browser. To get them back after a reinstall, or to have them in another browser, switch on Sync favorites in its settings (from the next extension version) and connect your account. Do the same in the other browser, or after the reinstall, and they are there again.

It works for emotes from cyex.tv, 7TV, BTTV, FFZ, Twitch and Kick, up to 1.000. The list is private: only you see it, in the extension.

Disconnect stops the sync and keeps the favorites in that browser. See also the [privacy policy](/privacy).`],
    ['other-providers', 'Does it show 7TV, BTTV, and FFZ emotes too?', ['extension', '7tv', 'bttv', 'ffz', 'emotes'], 'betterttv frankerfacez conflict together',
`Yes. Each provider has its own toggle in the extension settings. If you already run another emote extension, cyex.tv leaves overlapping features like emote pickers and Tab completion to it so they don’t clash.`],
    ['emotes-not-showing', 'Emotes aren’t showing in chat. What should I check?', ['extension', 'emotes', 'problem', 'channel'], 'not working broken missing fix invisible text only',
`1. Check that the channel has an active set: open \`cyex.tv/channels/twitch/<login>\` or \`cyex.tv/channels/kick/<login>\`.
2. Make sure cyex.tv is switched on in the extension settings.
3. Refresh the chat page. After installing or updating the extension, tabs that were already open need it.
4. Check the spelling. Emotes match whole words and are case-sensitive, so \`kekw\` isn’t \`KEKW\`.
5. If only your personal emotes are missing, the channel may have [personal emotes](/help/personal-set) turned off.

Still nothing? Use [Report a bug](/help/report-a-bug) and say which browser and which channel.`],
    ['cosmetics-not-showing', 'My badge or paint isn’t showing in chat', ['extension', 'badges', 'paints', 'problem'], 'not working missing broken badge paint font',
`1. Open Cosmetics on [your profile](/me) and check that it’s picked there. Owning one isn’t enough.
2. If it comes from a subscription, it only shows while the subscription is running.
3. Check that you chat with an account that’s linked under [Account](/me/settings/account). Cosmetics follow the linked Twitch or Kick account.
4. Give it a minute or two, then refresh chat.

Only people using the cyex.tv extension or a supported chat client see cosmetics.`],
    ['hide-twitch-parts', 'Can the extension hide clutter on Twitch or Kick?', ['extension', 'twitch', 'kick', 'hide'], 'clutter clean remove interface',
`Yes. Open Settings → Hide on Twitch or Hide on Kick to turn off site elements you don’t use, one switch at a time. Nothing is hidden by default.`],
  ]),
  group('uploading', 'Uploading and review', [
    ['what-files', 'What files can I upload?', ['upload', 'emotes', 'limits', 'avif', 'gif'], 'size format png webp jpeg apng megabytes pixels dimensions frames animated resolution',
`GIF, PNG, APNG, JPEG, WebP or AVIF up to 8 MB, 1.000 × 1.000 px, 1.000 frames, 50 fps, and an aspect ratio between 1:8 and 4:1. One run of an animation can be up to 30 seconds long. Square or wide pictures read best at chat height (28 px); very tall images end up tiny. Use Upload in the header, and check the [emote guidelines](/guidelines) first.`],
    ['import-emotes', 'How do I bring my emotes over from 7TV, BTTV or FFZ?', ['import', '7tv', 'bttv', 'ffz', 'upload', 'emotes'], 'transfer migrate move copy betterttv frankerfacez',
`1. Open Uploaded emotes on [your profile](/me).
2. Select Import from other platforms, then Look for my emotes.
3. Pick the emotes you want and start the import. You can keep using the site meanwhile.

You can import emotes you uploaded there yourself. cyex.tv finds them through the Twitch or Kick account you signed in with, so link the account you use on the other platform first: 7TV is asked about your Twitch and Kick user IDs, BTTV and FFZ about your Twitch one. Nobody is asked before you select Look for my emotes.

An import takes up to 1.000 emotes at a time and doesn’t count towards your upload limits. Emotes that 7TV or FFZ already lists publicly usually stay public here. The rest go through review, and so do all from BTTV, where nobody reviews channel emotes. Emotes you imported before are skipped.`],
    ['why-pending', 'Why is my emote pending review?', ['review', 'upload', 'emotes', 'unlisted'], 'waiting approval approve pending how long moderator',
`Most uploads start unlisted. Anyone with the link can view your emote and add it to their channel, and it shows on your profile. Public listing lets people find it in search and browse. Personal use lets you use it in other channels that allow personal emotes.`],
    ['instant-approval', 'What is upload standing?', ['review', 'upload', 'standing'], 'karma points streak trust skip queue',
`Points you earn when reviewers approve your emotes for public listing. A streak of approvals earns more per emote. Imported emotes don’t add points. Denied or removed emotes cost points, and points slowly drop when you haven’t had an approval for a while.

With enough points, your new uploads are listed publicly right away. Personal use is still reviewed by a person.

You find yours under Upload standing on [your profile](/me). The current numbers are in the [emote guidelines](/guidelines#standing).`],
    ['personal-use-approval', 'What does “approved for personal use” mean?', ['review', 'personal emotes', 'upload'], 'approve allowed denied',
`Personal emotes appear in your messages across any channel that allows them, so moderators review them separately from public listings. An emote can be publicly listed without being approved for personal use, or the other way around. Only emotes approved for personal use can be added to a personal set. Both statuses appear on the emote’s page. When a moderator denies one you get a notification, with the reason if they gave one.`],
    ['rejected', 'My emote’s public listing was denied. Can people still use it?', ['review', 'upload', 'problem'], 'rejected denied refused declined appeal unlisted deleted removed',
`Yes. It stays unlisted: it isn’t in search, but anyone can open it by its link or from your profile, add it to their sets, and see it in chat. Check your notifications for the reason, if the moderator gave one. A denied listing costs you a few points of [upload standing](/help/instant-approval).

An emote that breaks the [guidelines](/guidelines) is deleted or taken down instead. It’s gone from every set, and that costs more standing. Don’t upload it again.`],
    ['upload-refused', 'Why was my upload blocked?', ['upload', 'problem', 'limits', 'review'], 'error blocked fail failed cannot can’t too many rate',
`The message under the upload tells you which of these it is:

- The file is over a [size, dimension, frame or length limit](/help/what-files).
- The picture was taken down before. Those can’t be uploaded again.
- You uploaded more than 20 emotes in an hour. Wait a bit and try again.
- You have 20 emotes waiting for review. You can upload more once some are reviewed.
- Uploads are restricted for [your account](/help/account-restricted).`],
    ['emote-names', 'Which names can an emote have?', ['emotes', 'names', 'upload'], 'characters letters symbols rename code allowed unicode cyrillic japanese',
`1 to 100 characters without spaces: letters of any language, digits, and common symbols such as \`_\`, \`-\`, \`.\`, \`:\` and \`!\`. Names are case-sensitive. A name Twitch reads as a cheer, such as \`Cheer500\`, is refused.

The name is what people type in chat, so short and easy to spell works best. Two emotes can have the same name on cyex.tv, but not in the same set. If a name is taken in your set, give the emote [another name there](/help/set-alias).`],
    ['rename-emote', 'Can I rename an emote or change its tags?', ['emotes', 'names', 'tags', 'upload'], 'edit change alias',
`Yes. Open the emote from [Your profile](/me) and select Edit. Renaming or retagging an approved emote sends its public listing back to review (its personal-use approval stays). If you only want a different chat code in one set, add an alias inside that set instead.`],
    ['zero-width', 'What is a zero-width emote?', ['zero-width', 'emotes', 'upload'], 'overlay stack hat layer',
`An overlay emote that stacks on top of the emote right before it in chat, such as hats, sparkles, or rain. Mark it as zero-width when uploading or later from the emote’s edit dialog. Zero-width emotes need a transparent background and shouldn’t obscure the emote underneath.`],
    ['private-emotes', 'What’s the difference between private and unlisted?', ['private', 'unlisted', 'emotes', 'privacy'], 'hidden visibility secret',
`Private is a toggle you control when uploading or editing an emote. Only you and editors you authorize can add a private emote to sets, and it’s excluded from search, browse, and your profile. Every other upload starts unlisted: until a moderator approves its public listing, it stays out of search and browse, but anyone can open it from your profile or by its link and add it to a channel’s set. Both still render in chat wherever their sets are active.`],
    ['nsfw', 'Can I upload NSFW emotes?', ['rules', 'upload', 'emotes'], 'porn sexual adult gore nudity',
`No. Sexual, explicit, or gory emotes aren’t allowed on cyex.tv, so there is no NSFW flag. Emotes that break this rule, or Twitch’s and Kick’s own content rules, are removed. See [Emote guidelines](/guidelines#nsfw).`],
    ['seasonal-emotes', 'What is a seasonal version of an emote?', ['seasonal', 'emotes', 'upload'], 'christmas halloween easter holiday version theme',
`A holiday look for an existing emote, such as the same emote with a Santa hat. Linking it to the original lets channels show it in place of the original during that season.

You can add one in two ways:

- While uploading, turn on Seasonal version, then pick the season and the original.
- On the original’s page, open Seasonal and select Suggest a seasonal version.

Moderators check each link before it shows. To use seasonal versions in your channel, see [seasonal themes](/help/seasonal-themes).`],
    ['merged-emotes', 'Why does an emote link redirect to a different emote?', ['emotes', 'review', 'sets'], 'redirect duplicate merge copy',
`When duplicate uploads exist, staff can merge a duplicate into the original so channels don’t lose a working emote. Sets using the duplicate switch automatically to the original while keeping their existing aliases, and old links redirect there. Both owners are notified.`],
    ['give-emote-away', 'Can I transfer an emote to another account?', ['emotes', 'account', 'ownership'], 'transfer move owner give',
`Not directly. Only cyex.tv staff can transfer emote ownership between accounts, and you can’t claim someone else’s emote. If an emote genuinely needs to move, contact support with the emote’s link and the destination account.`],
  ]),
  group('sets-and-channels', 'Sets and channels', [
    ['what-is-a-set', 'What is an emote set?', ['sets', 'emotes', 'channel'], 'collection list',
`A list of emotes paired with the names people type in chat. You can keep multiple sets (for example, seasonal or event sets) and switch which one is active on your channel at any time.

Emotes in your active set carry a small emote icon wherever you see them on the website.`],
    ['use-in-channel', 'How do I activate a set on my channel?', ['sets', 'channel', 'dashboard'], 'activate enable active turn on use',
`Create a set on [your profile](/me), add emotes from search or emote pages, then pick it as your active set on your [Channel dashboard](/me/settings/dashboard). Chat updates live within seconds.`],
    ['edit-set', 'How do I rename a set or change its size?', ['sets', 'names', 'limits', 'editors'], 'edit rename capacity slots tags settings bigger smaller',
`Open the set from Sets on [your profile](/me) and select Edit. There you can change its name, its capacity up to the slots you’ve unlocked, and its tags.

A set at your maximum grows by itself when you unlock more slots. If you made a set smaller on purpose, it stays that size.

Editors who may manage your sets can do the same. Your personal set keeps its name, and its slots come from your plan.`],
    ['set-alias', 'Can I give an emote a different name in my set?', ['sets', 'emotes', 'names'], 'alias rename code custom name duplicate',
`Yes. Open the set from Sets on [your profile](/me), open the emote’s menu and select Names in this set. It only applies to that set, and the emote’s own page keeps its name.

The same emote can also be in a set several times under different names. Each name takes one slot.`],
    ['personal-set', 'What is a personal set?', ['personal emotes', 'sets', 'emotes'], 'everywhere any channel own slots',
`A set of emotes that follows you into any channel that allows personal emotes. Only emotes approved for personal use can be added (pending or denied ones can’t). Every account starts with 3 slots by default (staff can raise limits via roles or overrides). You can set custom aliases in your personal set, and any channel owner can disable personal emotes in their chat.`],
    ['no-personal-emotes', 'Can I turn off personal emotes in my channel?', ['personal emotes', 'channel', 'dashboard'], 'disable block turn off viewers',
`Yes. On your [Channel dashboard](/me/settings/dashboard), open Channel settings and turn off personal emotes. Emotes from personal sets and event sets then stay text in your chat. Your channel’s own set isn’t affected.`],
    ['global-set', 'Why do some emotes work in every channel?', ['sets', 'emotes'], 'everywhere every channel default',
`Those belong to the global set, which is active in every chat automatically. The cyex.tv team keeps the global set small.`],
    ['set-schedule', 'Can my channel switch sets on a schedule?', ['sets', 'channel', 'schedule', 'dashboard'], 'timer automatic switch time night weekly',
`Yes. On your [Channel dashboard](/me/settings/dashboard), open Schedules, pick the channel, select Add schedule, pick a set, then choose every week (days, from and until) or one time. Times use your browser’s time zone, which is saved with the schedule. If you pick a set by hand while a schedule runs, your pick wins and stays until the next scheduled start. When the schedule ends, the channel goes back to the set it had before.`],
    ['seasonal-themes', 'How do I show seasonal emotes in my channel?', ['seasonal', 'sets', 'channel'], 'christmas halloween theme holiday automatic',
`1. Open your channel’s set from Sets on [your profile](/me) and select Themes.
2. Select Add theme and pick a season, or make your own.
3. Check which emotes change. You can pick another version or keep the normal emote.
4. Turn on Switch on and off with the season, or switch the theme by hand whenever you like.

Chatters keep typing the same names, and a theme takes no extra slots. Back to normal ends it at any time.`],
    ['set-history', 'Can I undo changes to a set?', ['sets', 'restore', 'editors'], 'undo history backup recover deleted mistake log who changed',
`Yes. Open the set from Sets on [your profile](/me) and select Activity. It lists the latest additions, removals and renames, and who made them.

As the owner you also see Snapshots, one for each of the last days. Pick one, check how many emotes it adds and removes, then select Restore. Settings and editors stay as they are.`],
    ['set-full', 'My set is full. Can I get more slots?', ['sets', 'limits', 'subscription'], 'slots capacity more space maximum',
`Channel sets hold up to {slots.base} emotes. A [subscription](/me/subscription) adds {slots.step} slots right away and {slots.step} more for each subscribed month, up to {slots.max}. Slots you’ve unlocked stay yours when the subscription ends.

Without a subscription, remove emotes your chat no longer uses, or make a second set and [switch between them](/help/set-schedule).

A very big set loads bit by bit when you open it.`],
    ['check-names', 'What does Check names do?', ['sets', 'names', '7tv', 'bttv', 'ffz'], 'conflict clash duplicate same',
`On a set’s page, Check names compares the names in your set with your channel’s 7TV, BTTV and FFZ sets and their global sets, so two emotes don’t answer to the same word in chat. Names have to match exactly, capitals included. Twitch’s and Kick’s own emotes aren’t included. Results are kept for a few minutes, so checking again right away shows the same answer.`],
  ]),
  group('modifiers', 'Emote modifiers', [
    ['emote-modifiers', 'How do I use emote modifiers?', ['modifiers', 'emotes', 'chat'], 'effects wide flip spin rainbow shake',
`Type an emote’s name, then a plus and a short code, with no spaces: \`KEKW+w\` shows it twice as wide. Up to three codes stack, like \`KEKW+w+f\`. Codes are lowercase. An unknown code or more than three leave the word as plain text, and one message shows at most 8 modified emotes. They work on emotes from any provider, in chat clients that support them.`],
    ['modifiers-in-my-channel', 'Can I turn modifiers off in my channel?', ['modifiers', 'channel', 'dashboard'], 'disable turn off effects',
`Yes. On your [Channel dashboard](/me/settings/dashboard), open Channel settings and pick All, Still only (no Spin, Shake or Rainbow), or Off. Editors with the channel settings permission can change it too. Moving modifiers also stay still for anyone whose system asks for reduced motion.`],
  ]),
  group('editors', 'Editors', [
    ['what-are-editors', 'What are editors?', ['editors', 'channel', 'sets'], 'moderator mod access manage add',
`People you trust to manage your emotes and sets, usually your channel moderators. Add them by Twitch or Kick username under [Editors](/me/settings/editors) once they’ve signed in to cyex.tv at least once.`],
    ['editor-permissions', 'What can an editor do?', ['editors', 'sets', 'channel'], 'rights allow access moderator',
`Only what you allow: adding or removing emotes in specific sets or all sets, creating and editing sets, changing your channel’s active set, managing other editors (never above their own permissions), or changing your equipped badge and paint. You can adjust or revoke access anytime.`],
    ['editor-of-someone', 'How do I manage a channel I edit for?', ['editors', 'channel', 'sets'], 'manage other mod',
`Accounts you can edit appear under Editing for in [Editors](/me/settings/editors) and in the header quick search. Open an account to manage its sets and channels within the permissions you were granted.`],
  ]),
  group('cosmetics', 'Badges, paints and shop', [
    ['what-are-cosmetics', 'What are badges and name paints?', ['badges', 'paints', 'chat', 'cosmetics'], 'color colour gradient name username',
`A badge is a small icon beside your name in chat, and a paint styles your username with custom colors, gradients, or animations. Viewers using the cyex.tv extension see them on Twitch and Kick.`],
    ['get-cosmetics', 'How do I get badges and paints?', ['badges', 'paints', 'shop', 'codes', 'cosmetics'], 'buy unlock earn equip wear',
`You can buy them in the [shop](/shop) (for yourself, several at once in a cart, or as a gift; press an item’s picture to try it on your name, with the badges and paints you own and any name font), redeem a [code](/redeem), or receive them from the cyex.tv team. Once unlocked, equip them on your profile under Cosmetics.`],
    ['name-fonts', 'How do I change the font of my name?', ['fonts', 'subscription', 'cosmetics', 'chat'], 'typeface letters name style',
`With a [subscription](/me/subscription), open Cosmetics on [your profile](/me) and pick one under Name font. It works together with a paint, and people using the cyex.tv extension see it in chat.

The fonts have the letters A to Z, digits and \`_\`. If your display name has other characters, it shows in the normal font. You can try every font on in the [shop](/shop) first: open an item and pick Fonts. When the subscription ends, the list goes away. Your pick is kept and shows again when you resubscribe.`],
    ['discord-role', 'How do I get the subscriber role on Discord?', ['discord', 'subscription', 'gifts', 'codes'], 'roles server missing lost',
`1. Connect Discord under [Account](/me/settings/account).
2. Join [our Discord server](https://discord.cyex.tv) with the same Discord account.

The role follows by itself, usually within a few minutes and at the latest after an hour. It makes no difference whether you paid for the subscription, got it as a gift or used a code.

When the subscription ends or you disconnect Discord, the role goes away again. Others in the server can see that you have it.`],
    ['deck-badge', 'Can I wear my cyex deck badge on cyex.tv?', ['cyex deck', 'badges', 'cosmetics'], 'app windows',
`Yes. Open the Cosmetics tab on [your profile](/me) and switch from cyex.tv to cyex deck, then pick one of your deck badges; it saves at once. It works through the Twitch account you linked to cyex.tv, so there is no second sign-in. In chat your cyex.tv badge and your deck badge show together. cyex Plus is only shown here; you manage it on cyex.app.`],
    ['who-sees-cosmetics', 'Who can see which cosmetics I own?', ['cosmetics', 'privacy', 'badges', 'paints'], 'collection inventory public',
`Everyone. Your profile lists every badge and paint you own, next to the ones you show in chat. When and how you got them isn’t shown.`],
    ['redeem-a-code', 'How do I redeem a code?', ['codes', 'shop', 'problem', 'trial'], 'redeem voucher gift key invalid expired free checkout stack several already subscribed next payment',
`Open [Redeem](/redeem) while signed in, enter the code and confirm. What it gives is added to your account right away, unless the code starts with a checkout.

A code can start a free subscription trial. The page says so first. Continue to checkout opens a new tab where you add your payment details; if your browser blocks it, use the link on the page. Nothing is charged then, and nothing is added or counted as used until you finish. After the free days it usually renews at the monthly price unless you cancel before; [Subscription](/me/subscription) shows whether yours will.

Already subscribed, or still have free time? The code’s days come after the time you have, and codes add up. You confirm the checkout for each such code, also when you did it before; nothing is charged. If you have a subscription, the new one takes it over, and the next payment comes after all your free days. A failed payment has to be sorted out first.

Not finished yet? See [how long the code is held for you](/help/code-held).

If a code doesn’t work, the page says why: it was typed wrong, it has expired, it reached its limit, someone else is finishing its checkout, or you already used it.`],
    ['code-held', 'Why is a code held, and for how long?', ['codes', 'trial', 'problem', 'subscription'], 'someone is finishing this code checkout tab closed continue later again reserved hold two hours',
`A code that starts with a checkout is held for you for 2 hours from when you redeem it, but never past the code’s own end. The page shows the exact time.

Closed the tab, or want to finish later? Enter the same code again before that time to reopen your checkout. This doesn’t add more time. After it, the hold is dropped: nothing was charged, neither you nor the code counts it as used, and anyone can use it, including you if it still works.

“A checkout for this code is still being finished” means you just finished yours and it isn’t confirmed yet, or other people hold every use the code has left. If they don’t finish, it’s free again, usually within 2 hours, so try later if the code hasn’t ended by then. A code with several uses holds only one per person, so others can use the rest at the same time.`],
    ['shop-cart', 'How does the shop cart work?', ['shop', 'payments', 'gifts'], 'buy basket checkout',
`Collect items with the cart button, then open Cart at the top of the [shop](/shop) and pay for all at once. To add a gift, pick who gets it in the gift dialog and choose Add to cart; an item can be in it for you and for each person. Up to 25 items in one currency, kept on this device for your account. Anything sold out, no longer on sale or already owned (by you, or by the person you gift it to) is marked and left out of the total.`],
    ['gift-cosmetics', 'How do I send someone a gift?', ['shop', 'gifts', 'subscription'], 'present friend give someone',
`- A badge or paint: open it in the [shop](/shop) and choose to gift it, then pick who gets it.
- A subscription: open [Subscription](/me/subscription) and select Gift a subscription. You can give one month or one year, and stay anonymous if you like.

The person needs a cyex.tv account and gets a notification. If they already have a subscription, the gifted time starts when their current time ends, and [their next payment waits for it](/help/free-days).`],
    ['events', 'What are events and event sets?', ['events', 'emotes', 'cosmetics'], 'event set claim campaign reward',
`Events are limited-time campaigns by the cyex.tv team. Depending on the event, you claim it on its page while it’s open, redeem a code, or get it from the team.

An event set is a small set of emotes you earned at an event. It works for you in every channel that allows personal emotes, and doesn’t use up your personal slots.`],
    ['shop-payments-refunds', 'How do payments and refunds work?', ['shop', 'payments', 'refunds'], 'money back card invoice polar stripe link tax receipt chargeback',
`Everything new is sold through Stripe: its company Link is the Merchant of Record and handles checkout, invoices and taxes. Polar does the same only for subscriptions started there. Your receipt shows which one sold to you. cyex.tv never receives your card details. Cosmetics arrive as soon as the payment is confirmed. For a refund, ask [Link support](https://support.link.com/topics/sold-through-link) or write to support@cyex.tv; the provider’s buyer terms and consumer law apply, and in the EU and UK you can withdraw within 14 days. If an order is fully refunded or charged back, the cosmetics it gave are taken back, unless you also got them another way. Subscription days it gave end too, and a payment that had moved back for them comes forward again, with at least 3 days’ notice. See our [Terms of service](/terms#shop) for details.`],
    ['payment-problems', 'I paid but didn’t get anything', ['shop', 'payments', 'problem', 'subscription'], 'not received missing pending failed charged',
`1. Wait a minute and reload. The payment has to be confirmed first.
2. Check that you’re signed in to the account you bought it with.
3. Open [Billing](/me/settings/billing). It lists your orders and their status.
4. Bought a cosmetic? It’s added to your collection. Pick it under Cosmetics on [your profile](/me) to wear it.

If the order says paid and it’s still missing, email support@cyex.tv with your cyex.tv username and the order’s date. Never send card details.`],
  ]),
  group('subscription', 'Subscription', [
    ['subscription', 'What do I get with a subscription?', ['subscription', 'cost', 'badges', 'paints', 'limits'], 'plus premium benefits perks sub price what do i get',
`- More emote slots: {slots.step} more for your channel sets right away and with each subscribed month, up to {slots.max}, and a bigger personal set.
- A [custom profile picture](/help/profile-picture), animated if you like.
- An [offline screen](/help/offline-screen) for your channel page.
- [Name fonts](/help/name-fonts) for your name in chat.
- Subscriber badges and name paints, with more unlocking as your months add up.

You see the current price and both plans, monthly and yearly, under [Subscription](/me/subscription) once you’re signed in. Subscribe there, or at the top of the [shop](/shop). The month ladder on the same page shows how far you are to your next badge or paint.`],
    ['manage-subscription', 'How do I cancel or change my subscription?', ['subscription', 'payments', 'cancel'], 'stop end renew switch yearly monthly plan change card',
`Open [Subscription](/me/subscription).

- Cancel subscription stops the renewal. You keep everything until the end of the time you paid for.
- Resume subscription turns the renewal back on while that time is still running.
- Switch to yearly or monthly changes the plan at your next renewal. You pay nothing before that.
- Manage billing opens our payment provider’s page, where you find invoices and change your card.`],
    ['free-days', 'When is my next payment if I have free days?', ['subscription', 'payments', 'gifts', 'codes', 'shop'], 'next charge date moved renewal bundle shop item gift code stack trial runs out',
`Free days always come first. If your subscription renews and you get days from a gift, a code or a shop item, your next payment moves back by that many days. [Subscription](/me/subscription) and [Billing](/me/settings/billing) show the exact day and the amount. The new day can take a few minutes to appear.

If your subscription doesn’t renew, the days are added to the end, and you see the day it runs out. Resume it, and the next payment comes after all your free days.

Our payment provider may call the free days a trial in its emails. You keep your plan, and your subscribed months go on counting.

If the order or gift the days came from is refunded, those days end and the payment moves forward again, with at least 3 days’ notice.`],
    ['move-subscription', 'How do I move my subscription to Stripe?', ['subscription', 'payments', 'stripe', 'polar'], 'transfer migrate switch provider new checkout card charged twice link old invoice receipt',
`If your subscription is paid through Polar and [Subscription](/me/subscription) offers Move my subscription, you can bring it over to Stripe:

1. Choose Move my subscription.
2. Enter your card on Stripe’s page.

Nothing is charged until the time you’ve already paid for ends. As a thank-you, 30 free days are added on top while the offer runs; the page shows the date of your first payment. Your renewal with Polar stops by itself, so you never pay both. Polar may email you that the subscription there has ended; that’s expected. Your months, badges and paints stay as they are.

After the move, Manage billing on [Subscription](/me/subscription) opens Stripe’s page, with your card and the invoices from then on. Invoices from before are in the receipts Polar sent to your email.

If you’ve only paid for something else through Polar, like a shop item, and your subscription time came from a gift or a code, you may see the offer too. It then starts a subscription after the time you have, with the same 30 free days.

The button isn’t shown in the last three days before a renewal. Wait until it has renewed, then it’s back.`],
    ['subscription-ends', 'What happens when my subscription ends?', ['subscription', 'cancel', 'badges', 'paints'], 'lose keep expired lapse after stop',
`You keep what you earned, but some of it can’t be used until you subscribe again:

- Subscriber badges and paints stay in your collection. You can’t wear them for now.
- Your profile picture goes back to the one from Twitch or Kick, and your offline screen and name font stop showing. All of them are kept.
- Emote slots you unlocked for channel sets stay.
- Your personal set goes back to its normal size. Emotes over that size stay in it, but you can’t add more until it’s under the limit.

Things you bought in the shop aren’t affected. [Subscription](/me/subscription) shows the months you reached; subscribe again there to carry on from them.`],
    ['profile-picture', 'How do I change my profile picture?', ['picture', 'subscription', 'account'], 'avatar pfp animated gif upload change',
`Without a subscription, cyex.tv shows your Twitch or Kick picture. Change it there and it updates here.

With a [subscription](/me/subscription), open [Settings → Profile](/me/settings/picture) and upload a picture, still or animated, up to 8 MB. Pictures that aren’t square are cropped to the centre. Your last few pictures are kept, so you can switch back with one click.

The [emote guidelines](/guidelines) apply to pictures too.`],
    ['offline-screen', 'What is an offline screen?', ['offline screen', 'subscription', 'channel', 'twitch', 'kick'], 'video banner clip loop stream',
`A short looping clip or picture on your channel page while you aren’t live. Viewers with the cyex.tv extension or cyex deck see it.

With a [subscription](/me/subscription), upload one under [Settings → Profile](/me/settings/picture): a video, GIF or picture up to 100 MB, at least 1.280 × 720 px and up to 4K. Moving ones can be up to 15 seconds long. Sound is removed. You can upload 5 a day, and your last 3 are kept.`],
  ]),
  group('account-and-privacy', 'Account and privacy', [
    ['link-accounts', 'How do I link Twitch, Kick and Discord to one account?', ['account', 'sign-in', 'twitch', 'kick', 'discord', 'channel'], 'connect add platform merge second',
`Open [Account](/me/settings/account) and add the platform under Connections. You sign in there once to confirm that it’s yours. After that you can sign in to cyex.tv with any of them, and choose which name you go by.

If it says the account is already linked to another cyex.tv account, you signed in with it separately before. Sign in to that other account and disconnect it there, or delete that account, then link it here. If it’s the only login there, it can’t be disconnected; email support@cyex.tv and we’ll help.`],
    ['cant-sign-in', 'I can’t sign in', ['sign-in', 'account', 'problem'], 'login error stuck cannot blocked network ip',
`- Try again in a normal browser window with cookies allowed, and turn off blockers for cyex.tv.
- Use the same platform as last time. Signing in with one you haven’t linked makes a new, empty account.
- “This cyex.tv account is blocked” means our moderators blocked it. See [restricted accounts](/help/account-restricted).
- “Your network is restricted” means there was abuse from the connection you’re on, which can be a shared one such as a school, mobile network or VPN. Turn off your VPN or try another connection. If it still happens, email support@cyex.tv.`],
    ['account-restricted', 'My account or uploads are restricted. What can I do?', ['account', 'problem', 'rules', 'review'], 'banned ban blocked suspended appeal unban restricted uploads',
`A restriction on uploads stops new uploads, and everything else keeps working. Your inbox tells you when it starts, until when, and why, and your own profile lists every restriction with a countdown to its end. Some end on their own, others stay until a moderator lifts them. A blocked account can’t sign in, and its emotes are hidden; the sign-in page then says until when.

Other people only see on your profile that your account is temporarily or indefinitely restricted, not what it is about or why. A block with no end date also stops your subscription from renewing.

If you think it’s a mistake, email support@cyex.tv with your cyex.tv username, what happened, and why it should be lifted. A person reads every appeal. Please don’t make a new account to get around it; that can lead to a longer restriction.`],
    ['hide-emotes', 'Can I hide emotes or creators I don’t like?', ['hide', 'emotes', 'account'], 'block mute creator dislike filter',
`Yes. Open the menu on any emote and hide it, or hide everything by its creator. They no longer show on the website for you, and nobody else can see your list. You can show them again under [Settings → Hidden](/me/settings/hidden).

This is for the website. The extension keeps its own list on your device.`],
    ['notifications', 'How do I change my notifications?', ['notifications', 'account'], 'bell alerts popup messages turn off',
`Open [Settings → Notifications](/me/settings/notifications). For each kind you choose whether cyex.tv notifies you, and whether it also pops up while you’re on the site. A few important ones, such as an emote taken down or a login linked to your account, are always on. We don’t send emails.`],
    ['stop-animations', 'Can I stop emotes on the website from moving?', ['appearance', 'emotes', 'accessibility'], 'animation motion pause still theme dark light flashing',
`Yes. In [Settings → Appearance](/me/settings/appearance), turn on Pause animated emotes. They show a still frame and play while you hover over them. Reduced motion on the same page calms the rest of the site, and you can switch between dark and light mode there.`],
    ['what-we-keep', 'What data does cyex.tv store about me?', ['privacy', 'account', 'data'], 'gdpr personal information store ip address',
`Your Twitch or Kick user ID, username, display name, avatar URL, uploads, sets, channels, and account changes. To keep blocked accounts from coming back, we also keep the IP addresses you use the website from for 90 days. We never store your password or email address, and the extension never logs your chat messages. Read our [Privacy policy](/privacy) for the full breakdown, or download a copy of your data anytime under [Account](/me/settings/account).`],
    ['export-data', 'How do I download my data?', ['privacy', 'data', 'account'], 'download gdpr copy',
`Open [Account](/me/settings/account) and select Export my data. You get a JSON file with your account data, including your logins, emotes, sets, channels, editors, cosmetics, orders, renewing subscriptions and subscription payments. It doesn’t hold everything: for subscription periods, account restrictions, webhooks, bug reports or anything else you miss, and for any other privacy request, email privacy@cyex.tv.`],
    ['sign-out-everywhere', 'How do I sign out everywhere?', ['account', 'sign-in', 'security'], 'log out logout session hacked device',
`Select Sign out in the account menu to end this browser session, or go to [Account](/me/settings/account) → Sign out everywhere to end every browser and app sign-in and your own API token. Read-only API keys and tokens our staff made for you keep working; revoke those on the same page. You can also link or unlink platforms (keeping at least one) and pick your primary display name there.`],
    ['delete-account', 'Can I delete my account?', ['account', 'privacy', 'data'], 'remove erase close',
`Yes. Go to [Account](/me/settings/account), select Delete account, and enter one of your linked logins to confirm. Your account is hidden immediately and permanently erased after 30 days; sign back in within 30 days to restore it. Once erased, your personal data, sets, channels, cosmetics, and notifications are removed. Approved emotes still used in other people’s sets remain active there, credited to “Deleted user”. Records of payments and gifts stay for billing and accounting; the [privacy policy](/privacy) lists what else stays.`],
  ]),
  group('moderation', 'Reports and contact', [
    ['contact', 'How do I contact support?', ['contact', 'problem'], 'email support help human ticket reach staff',
`Email support@cyex.tv. Tell us your cyex.tv username, what you tried, and what happened. A link or a screenshot helps. People read and answer these, so it can take a few days.

- Something broken on the site: [report a bug](/help/report-a-bug).
- Your artwork, a photo of you, or illegal content: abuse@cyex.tv.
- Your personal data: privacy@cyex.tv.

We never ask for your password or card details.`],
    ['report-a-bug', 'How do I report a bug?', ['contact', 'problem'], 'broken error issue feedback',
`Select the bug icon in the header, or Report a bug in the menu on a phone. Say in a few words what went wrong and what you expected. The page you’re on and your browser are included for you. You need to be signed in.

If you use GitHub, you can also open an issue in the [issue tracker](https://github.com/cyex-tv/platform/issues).`],
    ['report-emote', 'How do I report an emote?', ['rules', 'emotes', 'contact'], 'flag offensive hate',
`Open the emote’s page, select Report, and pick or write a reason. Moderators review open reports in order.`],
    ['takedown-request', 'Someone uploaded my artwork or a photo of me.', ['copyright', 'rules', 'contact'], 'dmca stolen art photo artist legal',
`Email abuse@cyex.tv with the emote’s URL, what work or person it depicts, and how to reach you. We respond within a few days and act faster on urgent or illegal material. See [Takedowns](/takedowns) for details.`],
    ['what-takedown-does', 'What happens when an emote is taken down?', ['copyright', 'rules', 'emotes'], 'removed deleted dmca',
`It’s removed from every set live, its files are deleted from storage and purged from the CDN, and its hash is blocklisted so it can’t be re-uploaded. The emote’s owner gets a notification explaining why.`],
    ['for-developers', 'Can I use cyex.tv in my own app or bot?', ['developers'], 'api bot overlay graphql token documentation',
`Yes. The API is open and documented under [Developers](/developers): emotes, sets, cosmetics and live updates. Reading public data needs no key.

To let people sign in to your app with cyex.tv, [register the app](/help/register-an-app) first.`],
    ['register-an-app', 'How do I register an app?', ['developers', 'account'], 'oauth client id scope scopes bot sign in with',
`Open [Account](/me/settings/account), go to Apps and select Register an app. You get a client ID, and people see what your app may do before they approve it. [App sign-in](/developers#app-sign-in) explains the rest.`],
    ['developer-app-revoked', 'Why was my app revoked or limited?', ['developers', 'account', 'rules'], 'scope scopes permission removed blocked banned client id',
`Staff can remove a scope from an app or revoke it. You get a notification, with the reason if they gave one, and the app shows it under Apps.

- Revoked: everyone is signed out of the app and nobody can sign in with it. You can’t change or delete it, or register another app, until staff restore it.
- Scope removed: the app keeps working without that scope. You can’t add it back or delete the app.

If you think it’s a mistake, email support@cyex.tv with your app’s name and client ID.`],
  ]),
];

export const ARTICLES: Article[] = HELP.flatMap((g) => g.articles);
const BY_ID = new Map(ARTICLES.map((a) => [a.id, a]));
export const article = (id: string): Article | undefined => BY_ID.get(id);
export const groupOf = (a: Article): HelpGroup => HELP.find((g) => g.id === a.group)!;

/** Every tag, the ones on most articles first. */
export const TAGS: { tag: string; n: number }[] = (() => {
  const n = new Map<string, number>();
  for (const a of ARTICLES) for (const t of a.tags) n.set(t, (n.get(t) ?? 0) + 1);
  return [...n].map(([tag, count]) => ({ tag, n: count })).sort((a, b) => b.n - a.n || a.tag.localeCompare(b.tag));
})();

/** Words that say nothing about the topic: "how do i change my picture" looks for "change picture". */
const FILLER = new Set('a an and are be can cant could did do does for from get how i if in is it its me my of on or s so t that the there this to was we what when where which who why will with you your'.split(' '));

const fold = (s: string) => s.toLowerCase().normalize('NFKD').replace(/[\u0300-\u036f]/g, '').replace(/[’']/g, '');
const words = (s: string) => fold(s).split(/[^\p{L}\p{N}@.-]+/u).filter((w) => /[\p{L}\p{N}]/u.test(w));

const INDEX = new Map(ARTICLES.map((a) => [a.id, { title: fold(a.title), tags: a.tags.map(fold), also: words(a.also), text: fold(a.text) }]));

/** How well one word fits an article: its title first, then its tags and other words, then the text. */
function score(id: string, w: string): number {
  const x = INDEX.get(id)!;
  const starts = (list: string[]) => list.some((t) => t.split(' ').some((p) => p.startsWith(w)));
  if (new RegExp(`(^|[^\\p{L}\\p{N}])${w.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')}`, 'u').test(x.title)) return 8;
  if (starts(x.tags)) return 5;
  if (starts(x.also)) return 4;
  // One letter is in every text; a number has to stand on its own ("8 mb").
  if (/^\d+$/.test(w)) return x.text.split(/[^\p{L}\p{N}]+/u).includes(w) ? 1 : 0;
  return w.length > 1 && x.text.includes(w) ? 1 : 0;
}

/**
 * The articles that fit the words typed, the best first. Every word has to be found somewhere;
 * nothing typed (or only filler) gives them all, in the order of the page.
 */
export function search(query: string, opts: { tag?: string; group?: string } = {}): Article[] {
  const all = words(query);
  const kept = all.filter((w) => !FILLER.has(w));
  // The last word may still be being typed, so filler alone still searches when it is all there is.
  const look = kept.length ? kept : all;
  const from = ARTICLES.filter((a) => (!opts.tag || a.tags.includes(opts.tag)) && (!opts.group || a.group === opts.group));
  if (!look.length) return from;
  return from
    .map((a, i) => ({ a, i, s: look.map((w) => score(a.id, w)) }))
    .filter((x) => x.s.every((n) => n > 0))
    .sort((x, y) => y.s.reduce((p, c) => p + c, 0) - x.s.reduce((p, c) => p + c, 0) || x.i - y.i)
    .map((x) => x.a);
}

/** Up to `max` articles to read next: the most tags in common, the same topic breaking a tie. */
export function related(a: Article, max = 5): Article[] {
  return ARTICLES.map((b, i) => ({ b, i, n: b.id === a.id ? 0 : b.tags.filter((t) => a.tags.includes(t)).length * 2 + (b.group === a.group ? 1 : 0) }))
    .filter((x) => x.n > 1)
    .sort((x, y) => y.n - x.n || x.i - y.i)
    .slice(0, max)
    .map((x) => x.b);
}

/** The first sentence or so, for the page's description. */
export function summary(a: Article, max = 155, slots: SlotRules = DEFAULT_SLOTS): string {
  const t = fillSlots(plain(a.body), slots);
  if (t.length <= max) return t;
  return `${t.slice(0, t.lastIndexOf(' ', max - 1)).replace(/[,.;:]$/, '')}…`;
}

/** The article an old one-page address meant (/help#personal-set), if it named one. */
export const fromHash = (hash: string): string | null => {
  const id = hash.replace(/^#/, '');
  return BY_ID.has(id) ? id : null;
};

/** The few articles people open most, in this order. */
export const POPULAR: Article[] = ['first-steps', 'get-the-extension', 'emotes-not-showing', 'import-emotes', 'why-pending', 'subscription'].map((id) => BY_ID.get(id)!);

/** The words under the status link: what the API's readiness check said, or that it didn't answer. */
export function statusText(state: 'checking' | 'ok' | 'down'): string {
  if (state === 'ok') return 'The service is running.';
  if (state === 'down') return 'The service isn’t responding right now.';
  return 'Checking service status…';
}

/** One readiness check (GET /health/ready): true when the API answered 2xx within `ms`. Never throws. */
export async function checkStatus(base: string, f: typeof fetch = fetch, ms = 6000): Promise<boolean> {
  const ctl = new AbortController();
  const t = setTimeout(() => ctl.abort(), ms);
  try {
    const r = await f(`${base}/health/ready`, { signal: ctl.signal, credentials: 'omit', cache: 'no-store' });
    return r.ok;
  } catch {
    return false;
  } finally {
    clearTimeout(t);
  }
}
