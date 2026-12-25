// The questions on /help, as data: the page renders them in groups, the index lists them, and the
// filter matches a question on its own words and its answer. Answers are short and written as the
// rest of the site: [links](/path) into the site, `code` for names you type. Nothing here loads
// anything from elsewhere.
import { paragraphs, type Segment } from '$lib/docs/example';

export interface Question {
  id: string;
  q: string;
  /** Paragraphs of the answer (blank lines split them). */
  a: Segment[][];
  /** Lowercased question and answer text, what the filter looks in. */
  hay: string;
}

export interface HelpGroup {
  id: string;
  title: string;
  questions: Question[];
}

const plain = (segs: Segment[][]) => segs.map((p) => p.map((s) => s.text).join('')).join(' ');

function group(id: string, title: string, items: [id: string, q: string, a: string][]): HelpGroup {
  return {
    id,
    title,
    questions: items.map(([qid, q, a]) => {
      const answer = paragraphs(a);
      return { id: qid, q, a: answer, hay: `${q} ${plain(answer)}`.toLowerCase() };
    }),
  };
}

export const HELP: HelpGroup[] = [
  group('getting-started', 'Getting started', [
    ['what-is-cyex-tv', 'What is cyex.tv?',
      'An independent, open-source emote and chat cosmetics platform for Twitch and Kick. Upload emotes, organize them into sets, and activate a set on your channel. Anyone using the cyex.tv browser extension (or a supported chat client) sees them live in chat.'],
    ['do-i-need-an-account', 'Do I need an account?',
      'No. [Browsing emotes](/search), emote pages, sets, and profiles are public. You only need an account to upload emotes, manage sets, equip cosmetics, or configure your channel.'],
    ['how-do-i-sign-in', 'How do I sign in?',
      '[Sign in](/signin) with Twitch, Kick or Discord. cyex.tv never sees your password, doesn’t store your email address, and doesn’t keep platform access tokens after sign-in. You can link more than one to the same account under [Account](/me/settings/account).'],
    ['discord-sign-in', 'What is Discord sign-in for?',
      'Only for signing in. Discord doesn’t give you a channel, sets or emotes on cyex.tv, and cyex.tv only reads your Discord ID, name and avatar, never your email or servers. Your Discord name stays private: it isn’t shown on your profile or in search, and nobody can find or add you by it.'],
    ['what-does-it-cost', 'Does it cost anything?',
      'No. Uploading emotes, creating sets, and using them on your channel are free. Optional badges and name paints are available in the [shop](/shop), through a [redeem code](/redeem), or from the cyex.tv team. They only change how your name looks in chat.'],
  ]),
  group('extension', 'Browser extension', [
    ['get-the-extension', 'Where do I get the extension?',
      'From the [Chrome Web Store](https://chromewebstore.google.com/detail/cyextv/eaolhlilodknkmbjjfhnmbfhigbnamen) or [Firefox Add-ons](https://addons.mozilla.org/firefox/addon/cyex-tv/). Edge, Brave, Opera and other Chromium browsers use the Chrome Web Store too. The store keeps it up to date for you.'],
    ['which-browsers', 'Which browsers does it work in?',
      'Desktop Chrome, Edge, Brave, Opera, other Chromium browsers, and Firefox. Mobile browsers don’t support the extension.'],
    ['other-providers', 'Does it show 7TV, BTTV, and FFZ emotes too?',
      'Yes. Each provider has its own toggle in the extension settings. If you already run another emote extension, cyex.tv leaves overlapping features like emote pickers and Tab completion to it so they don’t clash.'],
    ['emotes-not-showing', 'Emotes aren’t showing in chat. What should I check?',
      'Check that the channel has an active set (`cyex.tv/channels/twitch/<login>` or `cyex.tv/channels/kick/<login>`), make sure cyex.tv is switched on in the extension settings, and refresh chat. Emotes match whole words and are case-sensitive. If a personal emote isn’t showing, the channel may have personal emotes turned off.'],
    ['hide-twitch-parts', 'Can the extension hide clutter on Twitch or Kick?',
      'Yes. Open Settings → Hide on Twitch or Hide on Kick to turn off site elements you don’t use, one switch at a time. Nothing is hidden by default.'],
  ]),
  group('uploading', 'Uploading and review', [
    ['what-files', 'What files can I upload?',
      'GIF, PNG, APNG, JPEG, WebP or AVIF up to 8 MB, 1.000 × 1.000 px, 1.000 frames, 50 fps, and an aspect ratio between 1:8 and 4:1. Square or wide pictures read best at chat height (28 px); very tall images end up tiny. Use Upload in the header, and check the [emote guidelines](/guidelines) first.'],
    ['why-pending', 'Why is my emote pending review?',
      'Most uploads start unlisted. Anyone with the link can view your emote and add it to their channel, and it shows on your profile. Public listing lets people find it in search and browse. Personal use lets you use it in other channels that allow personal emotes.'],
    ['personal-use-approval', 'What does “approved for personal use” mean?',
      'Personal emotes appear in your messages across any channel that allows them, so moderators review them separately from public listings. An emote can be publicly listed without being approved for personal use, or the other way around. Only emotes approved for personal use can be added to a personal set. Both statuses appear on the emote’s page, and any denial includes a reason in your notifications.'],
    ['zero-width', 'What is a zero-width emote?',
      'An overlay emote that stacks on top of the emote right before it in chat, such as hats, sparkles, or rain. Mark it as zero-width when uploading or later from the emote’s edit dialog. Zero-width emotes need a transparent background and shouldn’t obscure the emote underneath.'],
    ['merged-emotes', 'Why does an emote link redirect to a different emote?',
      'When duplicate uploads exist, staff can merge a duplicate into the original so channels don’t lose a working emote. Sets using the duplicate switch automatically to the original while keeping their existing aliases, and old links redirect there. Both owners are notified.'],
    ['private-emotes', 'What’s the difference between private and unlisted?',
      'Private is a toggle you control when uploading or editing an emote. Only you and editors you authorize can add a private emote to sets, and it’s excluded from search, browse, and your profile. Every other upload starts unlisted: until a moderator approves its public listing, it stays out of search and browse and only people with its direct link can view it. Both still render in chat wherever their sets are active.'],
    ['nsfw', 'Can I upload NSFW emotes?',
      'No. Sexual, explicit, or gory emotes aren’t allowed on cyex.tv, so there is no NSFW flag. Emotes that break this rule, or Twitch’s and Kick’s own content rules, are removed. See [Emote guidelines](/guidelines#nsfw).'],
    ['upload-refused', 'Why was my upload blocked?',
      'Usually the file exceeds a size, dimension, frame, or aspect-ratio limit (the error tells you which), or it matches an image that was previously taken down and hash-blocked from re-upload. Uploads are also capped at 20 per hour; if you hit the limit, wait a bit before trying again.'],
    ['give-emote-away', 'Can I transfer an emote to another account?',
      'Not directly. Only cyex.tv staff can transfer emote ownership between accounts, and you can’t claim someone else’s emote. If an emote genuinely needs to move, contact support with the emote’s link and the destination account.'],
    ['rename-emote', 'Can I rename an emote or change its tags?',
      'Yes. Open the emote from [Your profile](/me) and select Edit. Renaming or retagging an approved emote sends its public listing back to review (its personal-use approval stays). If you only want a different chat code in one set, add an alias inside that set instead.'],
  ]),
  group('sets-and-channels', 'Sets and channels', [
    ['what-is-a-set', 'What is an emote set?',
      'A list of emotes paired with the names people type in chat. You can keep multiple sets (for example, seasonal or event sets) and switch which one is active on your channel at any time.'],
    ['use-in-channel', 'How do I activate a set on my channel?',
      'Create a set on [your profile](/me), add emotes from search or emote pages, then pick it as your active set on your [Channel dashboard](/me/settings/dashboard). Chat updates live within seconds.'],
    ['personal-set', 'What is a personal set?',
      'A set of emotes that follows you into any channel that allows personal emotes. Only emotes approved for personal use can be added (pending or denied ones can’t). Every account starts with 3 slots by default (staff can raise limits via roles or overrides). You can set custom aliases in your personal set, and any channel owner can disable personal emotes in their chat.'],
    ['global-set', 'Why do some emotes work in every channel?',
      'Those belong to the global set, which is active in every chat automatically. The cyex.tv team keeps the global set small.'],
    ['set-schedule', 'Can my channel switch sets on a schedule?',
      'Yes. On your [Channel dashboard](/me/settings/dashboard), open Schedules, pick the channel, select Add schedule, pick a set, then choose every week (days, from and until) or one time. Times use your browser’s time zone, which is saved with the schedule. If you pick a set by hand while a schedule runs, your pick wins and stays until the next scheduled start. When the schedule ends, the channel goes back to the set it had before.'],
    ['set-full', 'My set is full. Can I get more slots?',
      'Channel sets hold up to 1.000 emotes by default. Remove emotes your chat no longer uses or create another set; staff can raise the capacity for larger channels.'],
    ['check-names', 'What does Check names do?',
      'On a set’s page, Check names compares the names in your set with your channel’s 7TV, BTTV and FFZ sets and their global sets, so two emotes don’t answer to the same word in chat. Names have to match exactly, capitals included. Twitch’s and Kick’s own emotes aren’t included. Results are kept for a few minutes, so checking again right away shows the same answer.'],
  ]),
  group('modifiers', 'Emote modifiers', [
    ['emote-modifiers', 'How do I use emote modifiers?',
      'Type an emote’s name, then a plus and a short code, with no spaces: `KEKW+w` shows it twice as wide. Up to three codes stack, like `KEKW+w+f`. Codes are lowercase. An unknown code or more than three leave the word as plain text, and one message shows at most 8 modified emotes. They work on emotes from any provider, in chat clients that support them.'],
    ['modifiers-in-my-channel', 'Can I turn modifiers off in my channel?',
      'Yes. On your [Channel dashboard](/me/settings/dashboard), open Channel settings and pick All, Still only (no Spin, Shake or Rainbow), or Off. Editors with the channel settings permission can change it too. Moving modifiers also stay still for anyone whose system asks for reduced motion.'],
  ]),
  group('editors', 'Editors', [
    ['what-are-editors', 'What are editors?',
      'People you trust to manage your emotes and sets, usually your channel moderators. Add them by Twitch or Kick username under [Editors](/me/settings/editors) once they’ve signed in to cyex.tv at least once.'],
    ['editor-permissions', 'What can an editor do?',
      'Only what you allow: adding or removing emotes in specific sets or all sets, creating and editing sets, changing your channel’s active set, managing other editors (never above their own permissions), or changing your equipped badge and paint. You can adjust or revoke access anytime.'],
    ['editor-of-someone', 'How do I manage a channel I edit for?',
      'Accounts you can edit appear under Editing for in [Editors](/me/settings/editors) and in the header quick search. Open an account to manage its sets and channels within the permissions you were granted.'],
  ]),
  group('cosmetics', 'Cosmetics and shop', [
    ['what-are-cosmetics', 'What are badges and name paints?',
      'A badge is a small icon beside your name in chat, and a paint styles your username with custom colors, gradients, or animations. Viewers using the cyex.tv extension see them on Twitch and Kick.'],
    ['get-cosmetics', 'How do I get badges and paints?',
      'You can buy them in the [shop](/shop) (for yourself, several at once in a cart, or as a gift), redeem a [code](/redeem), or receive them from the cyex.tv team. Once unlocked, equip them on your profile under Cosmetics.'],
    ['deck-badge', 'Can I wear my cyex deck badge on cyex.tv?',
      'Yes. Open the Cosmetics tab on [your profile](/me) and switch from cyex.tv to cyex deck, then pick one of your deck badges; it saves at once. It works through the Twitch account you linked to cyex.tv, so there is no second sign-in. In chat your cyex.tv badge and your deck badge show together. cyex Plus is only shown here; you manage it on cyex.app.'],
    ['who-sees-cosmetics', 'Who can see which cosmetics I own?',
      'Only you. Other people see the badge and paint you currently have equipped, never your full collection.'],
    ['shop-cart', 'How does the shop cart work?',
      'Collect items with the cart button, then open Cart at the top of the [shop](/shop) and pay for all at once. To add a gift, pick who gets it in the gift dialog and choose Add to cart; an item can be in it for you and for each person. Up to 25 items in one currency, kept on this device for your account. Anything sold out, no longer on sale or already owned (by you, or by the person you gift it to) is marked and left out of the total.'],
    ['shop-payments-refunds', 'How do payments and refunds work?',
      'Polar handles shop checkout, invoices and taxes as Merchant of Record. cyex.tv never receives your card details. Cosmetics arrive as soon as the payment is confirmed. Refunds follow the provider’s buyer terms and applicable consumer law; if an order is fully refunded or charged back, the cosmetics it gave are taken back, unless you also got them another way. See our [Terms of service](/terms#shop) for details.'],
  ]),
  group('account-and-privacy', 'Account and privacy', [
    ['what-we-keep', 'What data does cyex.tv store about me?',
      'Your Twitch or Kick user ID, username, display name, avatar URL, uploads, sets, channels, and account changes. We never store your password or email address, and the extension never logs your chat messages. Read our [Privacy policy](/privacy) for the full breakdown, or download a copy of your data anytime under [Account](/me/settings/account).'],
    ['sign-out-everywhere', 'How do I sign out everywhere?',
      'Select Sign out in the account menu to end this browser session, or go to [Account](/me/settings/account) → Sign out everywhere to end every active web, app, and token session. You can also link or unlink platforms (keeping at least one) and pick your primary display name there.'],
    ['delete-account', 'Can I delete my account?',
      'Yes. Go to [Account](/me/settings/account), select Delete account, and enter one of your linked logins to confirm. Your account is hidden immediately and permanently erased after 30 days; sign back in within 30 days to restore it. Once erased, your personal data, sets, channels, cosmetics, and notifications are removed. Approved emotes still used in other people’s sets remain active there, credited to “Deleted user”.'],
  ]),
  group('moderation', 'Moderation and takedowns', [
    ['report-emote', 'How do I report an emote?',
      'Open the emote’s page, select Report, and pick or write a reason. Moderators review open reports in order.'],
    ['takedown-request', 'Someone uploaded my artwork or a photo of me.',
      'Email abuse@cyex.tv with the emote’s URL, what work or person it depicts, and how to reach you. We respond within a few days and act faster on urgent or illegal material. See [Takedowns](/takedowns) for details.'],
    ['what-takedown-does', 'What happens when an emote is taken down?',
      'It’s removed from every set live, its files are deleted from storage and purged from the CDN, and its hash is blocklisted so it can’t be re-uploaded. The emote’s owner gets a notification explaining why.'],
    ['rejected', 'My emote was rejected. Can I upload it again?',
      'Yes. Check your notifications for the rejection reason, fix the issue, and upload a new version. Don’t re-upload an emote that was taken down for breaking the rules.'],
  ]),
];

export const ALL_QUESTIONS: Question[] = HELP.flatMap((g) => g.questions);

/** Whether a question matches the filter text: every word of it, anywhere in question or answer. */
export function matches(question: Question, text: string): boolean {
  const words = text.trim().toLowerCase().split(/\s+/).filter(Boolean);
  return words.every((w) => question.hay.includes(w));
}

/** The few questions people open most, shown first on /help (ids into HELP, in this order). */
export const POPULAR_IDS = ['get-the-extension', 'emotes-not-showing', 'what-files', 'why-pending', 'use-in-channel', 'delete-account'];

export const POPULAR: Question[] = POPULAR_IDS.map((id) => ALL_QUESTIONS.find((q) => q.id === id)).filter((q): q is Question => !!q);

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
