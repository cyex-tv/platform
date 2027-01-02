// A stand-in for api.cyex.tv, for looking at the site without the real stack:
//   node dev/mock-api.mjs            (listens on localhost:8787)
//   PUBLIC_API_URL=http://localhost:8787 npm run dev
// It answers the site's GraphQL operations with Twitch's global emotes (hotlinked from Twitch's own
// CDN, nothing is downloaded or stored here; see TWITCH below). MOCK_FACES=1 uses 300 made-up emotes
// drawn as little procedural faces (SVG) instead. The mock account's own uploads are always faces. "Signing in" sets a mock cookie; everything signed in lives in memory and
// resets when it restarts. MOCK_ADMIN=1, or opening /mock/admin once, gives the mock account
// every permission (/mock/admin?off clears it). MOCK_OPEN=1 is for a shared preview: every
// visitor counts as signed in as the staff account with every permission, no cookie needed.
// It also answers the browser extension's public reads (mock/extension.mjs): link a real channel
// and chatter with MOCK_TWITCH_CHANNEL / MOCK_TWITCH_USER (and the KICK pair) in the environment or
// in the gitignored dev/.env.mock, then load the extension's local beta.
// Development only; nothing here ships.
import { createHash } from 'node:crypto';
import { readFile } from 'node:fs/promises';
import { createServer } from 'node:http';
import { Kind, parse } from 'graphql';
import { inward, outward, inwardId, registerAll } from './snowflake.mjs';
import { withFileUrls } from './mock/file-urls.mjs';
import { ADMIN_ENV, BASE, HELP, helpNames, ME_ID, ME_SUMMARY, OPEN_ENV, ORIGIN, OWNERS, PORT } from './mock/config.mjs';
import { avatar, picture } from './mock/art.mjs';
import { emoteAs } from './mock/merge.mjs';
import { ALL, MINE, emote, nextUpload, trendAdds, trendPool, twitchUrl, wideOf } from './mock/emotes.mjs';
import { MODIFIERS } from './mock/modifiers.mjs';
import { CHANNELS, IDENTITIES, NOTES, PENDING_DELETION, RESTORE_COOKIE, accountHub, endConsoleToken, mintConsoleToken, setPendingDeletion, setRestoreCookie } from './mock/account.mjs';
import { SETS } from './mock/set-data.mjs';
import { FILE_EMOTES, NSFW_REFUSAL, PENDING, UNLISTED_REFUSAL, karmaHistoryOf, karmaOf, karmaUploaded } from './mock/review.mjs';
import { limitOf, limitsAnswer, pendingOf, publicLimitsRest } from './mock/roles.mjs';
import { grant } from './mock/entitlements.mjs';
import { ACCOUNT_EDITORS, EDITOR_CHANNELS, EDITOR_OF, PUBLIC_SETS, SHARED_SETS, myEditableChannels } from './mock/editors.mjs';
import { shopAnswer } from './mock/shop.mjs';
import { BADGE_ART, ORIGINAL_PX, BADGE_LADDER, C_IMAGES, PAINT_LADDER, UPLOADED, cosmeticsAnswer, ladderFiles, nextCosmeticSeq, releasedCatalog, userCosmeticsOut } from './mock/cosmetics.mjs';
import { activityAnswer, activityPageAnswer, emoteActivityAnswer, emoteActivityPageAnswer } from './mock/activity.mjs';
import { channelByLogin, emoteChannels, publicAccount, sorted } from './mock/directory.mjs';
import { accountSets, cloneSet, emoteGrant, err, findEmote, findSet, mayView, setEmotesOut, setOut } from './mock/sets.mjs';
import { accountByConnection, accountCosmetics, accountProfile, connectionOwner, quickSearch, searchAccounts } from './mock/people.mjs';
import { statusOf } from './mock/admin.mjs';
import { subscriptionAge } from './mock/subscription.mjs';
import { PERSONAL_FIELDS, personalLists } from './mock/personal.mjs';
import { eventsAnswer } from './mock/events.mjs';
import { topPeopleAnswer } from './mock/top-people.mjs';
import { META, noteOff, siteAnswer } from './mock/site.mjs';
import { emoteSlotsAnswer } from './mock/emote-slots.mjs';
import { staffMessagesAnswer } from './mock/staff-messages.mjs';
import { standingAnswer } from './mock/standing.mjs';
import { namesAnswer } from './mock/names.mjs';
import { statsAnswer } from './mock/stats.mjs';
import { UPLOAD_FILES, mosaicPng, multipart, probeImage } from './mock/uploads.mjs';
import { signedIn } from './mock/signed-in/index.mjs';
import { APPS } from './mock/signed-in/developers.mjs';
import { channelScreen, finishScreenUpload, screenArt, sendClip, setOfflineScenario, startScreenUpload, storeScreen } from './mock/offline-screens.mjs';
import { avatarArt, setAvatarScenario, uploadAvatar, userAvatars } from './mock/avatars.mjs';
import { badCursor, pageOf } from './mock/cursor.mjs';
import { extensionRead, linkedNote } from './mock/extension.mjs';
import { graphArg, userGraph, userRead } from './mock/users.mjs';
import { signedInAccount } from './mock/signed-in/account.mjs';
import { bulkAnswer } from './mock/bulk.mjs';
import { getRequest } from './mock/persisted.mjs';
import { addLink, emoteOf as seasonalEmote, seasonByKey, seasonalPublic } from './mock/seasonal.mjs';
import { DELETED, deletedHits, emoteChannelUses, lifecycleAnswer, deletedEmote } from './mock/emote-page.mjs';
// MOCK_HELP=1: cyexbot once in each editor list (after the other files used both).
if (HELP) {
  ACCOUNT_EDITORS.shift();
  EDITOR_OF.pop();
}
const SUBSCRIBER_OPS = /\b(subscriberRewards|subscriberRewardPreview|mySubscriberProgress|createSubscriberReward|updateSubscriberReward|deleteSubscriberReward|pushSubscriberReward|runSubscriberRewards|endSubscriberReward|setSubscriberRewardItemHidden|campaigns|createCampaign|updateCampaign|deleteCampaign|myCampaignOffers|claimCampaignOffer|dismissCampaignOffer|campaignRules|campaignRuleCatalog|validateCampaignRule|importCampaignRule|setCampaignRuleEnabled|deleteCampaignRule)\b/;
function newFields(q, v, session, admin = false) {
  if (SUBSCRIBER_OPS.test(q)) return null;
  if (/\b(mySessions|myConsoleToken|createConsoleToken|unreadNotificationCount|revokeSession|revokeOtherSessions|signOutEverywhere|exportMyData|deleteAccount|markNotificationsRead)\b/.test(q))
    if (!session) return err('Sign in to use this.', 'signed_out');
  // Each handler answers one new field; an operation may ask for several, and for older ones too.
  const id = v.accountId ?? v.id ?? '';
  const parts = [];
  const hub = session ? accountHub(q, v) : null;
  if (hub?._cookie || hub?.errors) return hub;
  if (hub) parts.push(hub);
  const has = (name) => new RegExp(`\\b${name}\\s*\\(`).test(q);
  if (PERSONAL_FIELDS.some((f) => new RegExp(`\\b${f}\\b`).test(q))) {
    if (!session) return err('Sign in to use this.', 'signed_out');
    const lists = personalLists(q, v);
    if (lists.errors) return lists;
    parts.push(lists);
  }
  // The undo window (ADR 0019): only the restore cookie sees and undoes the deletion.
  if (/\bpendingDeletion\b/.test(q)) return { data: { pendingDeletion: !session && RESTORE_COOKIE ? PENDING_DELETION : null } };
  if (/\brestoreAccount\b/.test(q)) {
    if (session || !RESTORE_COOKIE || !PENDING_DELETION) return err('Sign in to the deleted account to restore it.', 'signed_out');
    setPendingDeletion(null);
    return { data: { restoreAccount: true }, _cookie: 'mock_session=1; Path=/; HttpOnly; SameSite=Lax' };
  }
  if (has('accountProfile')) parts.push({ data: { accountProfile: accountProfile(id) } });
  if (has('accountByConnection')) parts.push({ data: { accountByConnection: accountByConnection(String(v.platform ?? '').toUpperCase(), v.platformId) } });
  // The user graph (ADR 0087): one `User` by ID, by connection, or as `me { user }`.
  if (has('user')) parts.push({ data: { user: userGraph(inwardId(String(graphArg(q, v, 'user', 'id') ?? '').trim()), { session, admin }) } });
  if (has('userByConnection')) {
    const platform = String(graphArg(q, v, 'userByConnection', 'platform') ?? '').toUpperCase();
    const asked = String(graphArg(q, v, 'userByConnection', 'id') ?? '').trim();
    const owner = connectionOwner(platform, asked);
    parts.push({ data: { userByConnection: owner ? userGraph(owner, { asked: { platform, id: asked }, session, admin }) : null } });
  }
  if (/\bme\s*\{[\s\S]*\buser\s*\{/.test(q)) {
    if (!session) return err('Sign in to use this.', 'signed_out');
    const me = signedInAccount('Me', null, v, admin)?.data?.me ?? { id: ME_ID };
    parts.push({ data: { me: { ...me, user: userGraph(ME_ID, { session, admin }) } } });
  }
  if (has('subscriptionAge')) parts.push({ data: { subscriptionAge: statusOf(id).blocked ? null : subscriptionAge(id) } });
  if (has('accountCosmetics')) {
    const list = accountCosmetics(v.accountIds ?? v.ids, /withNameColor\s*:\s*true/.test(q) || v.withNameColor === true);
    parts.push(list === null ? err('Look up at most 100 accounts at once.', 'too_many') : { data: { accountCosmetics: list } });
  }
  if (/\blimits\s*\{/.test(q)) parts.push({ data: { limits: limitsAnswer(session) } });
  if (has('searchAccounts')) parts.push(searchAccounts(v));
  if (has('quickSearch')) {
    const staff = !!session && admin;
    const extra = deletedHits(v, staff, (e) => e.name.toLowerCase().includes(String(v.query ?? '').trim().toLowerCase()));
    if (extra.refused) return extra.refused;
    const out = quickSearch(v);
    if (extra.hits.length && String(v.query ?? '').trim()) out.data.quickSearch.emotes = [...out.data.quickSearch.emotes, ...extra.hits].slice(0, 5);
    parts.push(out);
  }
  if (has('emoteChannelUses')) {
    const e = findEmote(v.id);
    const limit = Math.min(50, Math.max(1, v.limit ?? 8));
    const offset = Math.max(0, v.offset ?? 0);
    parts.push({ data: { emoteChannelUses: e && e.state === 'APPROVED' && !e.flags.private && offset <= 10000 ? emoteChannelUses(e, limit, offset, v.perAccount === true || /\bperAccount:\s*true\b/.test(q)) : [] } });
  }
  if (has('emoteLifecycle')) {
    const staff = !!session && admin;
    const e = findEmote(v.emoteId) ?? deletedEmote(v.emoteId, staff);
    // Pending emotes are their owner's and staff's only (as `emote`).
    const visible = e && (e.state === 'APPROVED' || (session && (staff || e.owner?.id === ME_ID)));
    parts.push(lifecycleAnswer(visible ? e : null, v, staff));
  }
  const top = topPeopleAnswer(q, v, session, admin);
  if (top?.errors) return top;
  if (top) parts.push(top);
  if (/\bmyEditableChannels\b/.test(q)) parts.push(session ? { data: { myEditableChannels: myEditableChannels() } } : err('Sign in to use this.', 'signed_out'));
  if (has('cloneSet')) parts.push(session ? cloneSet(v, session, admin) : err('Sign in to use this.', 'signed_out'));
  if (has('accountSets')) parts.push({ data: { accountSets: accountSets(id, v.preview) } });
  const events = eventsAnswer(q, v, session);
  if (events?.errors) return events;
  if (events) parts.push(events);
  const site = siteAnswer(q, v, session, admin);
  if (site?.errors) return site;
  if (site) parts.push(site);
  // Staff messages and what shows of restrictions (ADR 0123).
  const messages = staffMessagesAnswer(q, v, session, admin);
  if (messages?.errors) return messages;
  if (messages) parts.push(messages);
  // Upload standing settings (ADR 0070): public reads, the write for ADMIN.
  const standing = standingAnswer(q, v, session, admin);
  if (standing?.errors) return standing;
  if (standing) parts.push(standing);
  // Emote slot settings (ADR 0103): public reads, the preview and the write for ADMIN.
  const slots = emoteSlotsAnswer(q, v, session, admin);
  if (slots?.errors) return slots;
  if (slots) parts.push(slots);
  // Emote name rules: public reads, switching scripts for ADMIN (names.settings).
  const names = namesAnswer(q, v, session, admin);
  if (names?.errors) return names;
  if (names) parts.push(names);
  // Site statistics (ADR 0072): the staff page, for ADMIN.
  const stats = statsAnswer(q, v, session, admin);
  if (stats?.errors) return stats;
  if (stats) parts.push(stats);
  // Seasonal emotes (ADR 0063): the public reads here, and the refusal of the signed-in ones when signed out.
  const seasonal = seasonalPublic(q, v, session, admin);
  if (seasonal?.errors) return seasonal;
  if (seasonal) parts.push(seasonal);
  if (!parts.length) return null;
  const failed = parts.find((p) => p.errors);
  if (failed) return failed;
  return { data: Object.assign({}, ...parts.map((p) => p.data)) };
}

// New fields merge with whatever else the same operation asks for (the older handlers below).
function answer(body, session, admin) {
  const added = newFields(body.query ?? '', body.variables ?? {}, session, admin);
  if (!added) return baseAnswer(body, session, admin);
  if (added.errors || !added.data) return added;
  const base = baseAnswer(body, session, admin);
  return { ...added, data: base?.data && !base.errors ? { ...base.data, ...added.data } : added.data };
}

function baseAnswer(body, session, admin) {
  const q = body.query ?? '';
  const v = body.variables ?? {};
  // The subscriber reward operations first: their answers carry fields named like the cosmetics ones.
  if (session && SUBSCRIBER_OPS.test(q)) {
    const out = signedIn(body, v, admin);
    if (out) return out;
  }
  const cosmetic = cosmeticsAnswer(q, v, session, admin);
  if (cosmetic) return cosmetic;
  const shop = shopAnswer(q, v, session, admin);
  if (shop) return shop;
  if (/accountActivityPage\s*\(/.test(q)) return activityPageAnswer(v, session, admin);
  if (/emoteActivityPage\s*\(/.test(q)) return emoteActivityPageAnswer(v);
  if (/accountActivity\s*\(/.test(q)) return activityAnswer(v);
  if (/emoteActivity\s*\(/.test(q)) return emoteActivityAnswer(v);
  if (q.includes('query EmoteModifiers')) {
    // Before the bulk answers, which would take its emotes(ids:) for a lookup. The table, the
    // featured emotes the mock has (none of the real ids), and the first still public emotes as
    // searchEmotes(query: "", animated: false) gives them.
    const perPage = Math.min(100, Math.max(1, v.perPage ?? 24));
    const items = ALL.filter((e) => e.state === 'APPROVED' && e.visibility === 'PUBLIC' && !e.animated).slice(0, perPage);
    const featured = (v.ids ?? []).map((id) => ALL.find((e) => e.id === id && e.state === 'APPROVED')).filter(Boolean);
    return { data: { emoteModifiers: MODIFIERS, featured, searchEmotes: { items } } };
  }
  const bulk = bulkAnswer(q, v, session);
  if (bulk) return bulk;
  if (session) {
    const out = signedIn(body, v, admin);
    if (out) return out;
  }
  // Ratings are public (ADR 0041, amendment 2): anyone reads an account's standing and history,
  // without the names of private emotes unless it is their own or staff read it.
  if (q.includes('query AccountKarmaHistory') || q.includes('query AccountKarma')) {
    const data = { accountKarma: karmaOf(v.accountId) };
    if (q.includes('query AccountKarmaHistory')) data.accountKarmaHistory = karmaHistoryOf(v.accountId, v.first);
    return { data };
  }
  if (/\baccount\s*\(/.test(q) || /\bemoteChannels\s*\(/.test(q)) {
    const data = {};
    if (/\baccount\s*\(/.test(q)) data.account = publicAccount(v.id ?? v.accountId ?? '');
    if (/\bemoteChannels\s*\(/.test(q)) {
      const e = findEmote(v.id ?? v.emoteId);
      const limit = Math.min(50, Math.max(1, v.limit ?? 8));
      const offset = Math.max(0, v.offset ?? 0);
      data.emoteChannels = e && e.state === 'APPROVED' && !e.flags.private && offset <= 10000 ? emoteChannels(e, limit, offset) : [];
    }
    return { data };
  }
  if (q.includes('query Me') || /^\s*mutation/.test(q) || q.includes('query My') || q.includes('query EditSet'))
    return err('Sign in to use this.', 'signed_out');
  if (q.includes('query EmoteTrending')) {
    const e = ALL.find((x) => x.id === v.id);
    const window = v.window ?? 'WEEK';
    const rank = e ? trendPool(window).indexOf(e) + 1 : 0;
    return { data: { emoteTrending: rank > 0 && rank <= 100 ? { rank, channels: trendAdds(e, window), window } : null } };
  }
  if (q.includes('query Search')) {
    // As the API: the text (exact name or rough match), then type, owner, flags (all must be set; the
    // retired NSFW flag finds nothing, and `nsfw` changes nothing) and tags (all must be there).
    const text = (v.query ?? '').trim().toLowerCase();
    const terms = text.split(/\s+/).filter(Boolean);
    const flags = new Set(v.flags ?? []);
    const tags = [...new Set((v.tags ?? []).map((t) => t.trim().replace(/^#+/, '').toLowerCase()).filter(Boolean))].slice(0, 10);
    // Unlisted and private emotes are never in search or browse (ADR 0020); one person's emotes (their
    // profile) have the unlisted ones, pending included (ADR 0092).
    const theirs = v.owner ? [...ALL, ...MINE].filter((e) => ['APPROVED', 'PENDING'].includes(e.state) && e.visibility !== 'PRIVATE' && !e.flags.private && e.files.length > 0) : null;
    const extra = deletedHits(v, !!session && admin, (e) => e.state === 'APPROVED' && e.visibility === 'PUBLIC');
    if (extra.refused) return extra.refused;
    let hits = [...(theirs ?? ALL.filter((e) => e.state === 'APPROVED' && e.visibility === 'PUBLIC')), ...extra.hits];
    hits = v.exact && text
      ? hits.filter((e) => e.name.toLowerCase() === text)
      : hits.filter((e) => terms.every((t) => e.name.toLowerCase().includes(t) || e.tags.some((g) => g.includes(t))));
    if (v.animated === true) hits = hits.filter((e) => e.animated);
    if (v.animated === false) hits = hits.filter((e) => !e.animated);
    if (v.owner) hits = hits.filter((e) => e.owner?.id === v.owner);
    if (flags.has('NSFW')) hits = [];
    if (flags.has('ZERO_WIDTH')) hits = hits.filter((e) => e.flags.zeroWidth);
    if (flags.has('WIDE')) hits = hits.filter((e) => e.flags.wide);
    if (flags.has('PERSONAL_USE')) hits = hits.filter((e) => e.approvals?.personalUse === 'APPROVED');
    if (tags.length) hits = hits.filter((e) => tags.every((t) => e.tags.some((g) => g.toLowerCase() === t)));
    hits = sorted(hits, v.sort ?? 'RELEVANCE', v.window ?? 'WEEK');
    const p = pageOf(hits, v, 50, 300); // the API's search page: 1 to 300
    if (!p) return badCursor();
    return { data: { searchEmotes: { total: hits.length, ...p } } };
  }
  if (q.includes('query Emote(')) return { data: { emote: emoteAs(v.id, (id) => [...ALL, ...MINE, ...PENDING].find((e) => e.id === id && ['APPROVED', 'PENDING'].includes(e.state) && !(e.state === 'PENDING' && e.flags.private))) } };
  if (q.includes('query Channel')) {
    const c = channelByLogin(v.platform, v.login);
    return { data: { channelByLogin: c ? { separateSets: false, ...c } : null } };
  }
  if (q.includes('query SetEmotes(')) return setEmotesOut(v, session);
  if (q.includes('query Set(') || /\bset\s*\(\s*id:/.test(q)) {
    // Unknown ids and private sets you can't see are null.
    // `emotesUpTo`: a set with more slots comes without its emotes, for setEmotes to page through.
    const s = findSet(v.id);
    if (!s || !mayView(s, session)) return { data: { set: null } };
    const out = setOut(s);
    return { data: { set: v.emotesUpTo != null && out.slotsUsed > v.emotesUpTo ? { ...out, emotes: [] } : out } };
  }
  return err('Not in the mock.', 'not_implemented');
}

function read(req) {
  return new Promise((resolve) => {
    const chunks = [];
    req.on('data', (c) => chunks.push(c));
    req.on('end', () => resolve(Buffer.concat(chunks)));
  });
}

// Any local dev port may call the mock (several dev servers run at once); redirects go back to the
// site that sent the visitor, else to SITE_ORIGIN.
const LOCAL = /^http:\/\/(localhost|127\.0\.0\.1):\d+$/;
function siteOf(req) {
  const origin = req.headers.origin;
  if (origin && (LOCAL.test(origin) || OPEN_ENV)) return origin; // a shared preview is reached from other hosts
  try {
    const ref = new URL(req.headers.referer ?? '').origin;
    if (LOCAL.test(ref)) return ref;
  } catch {}
  return ORIGIN;
}

// Ids of emotes, accounts and sets are snowflakes on the wire (dev/snowflake.mjs); everything here is keyed by their ULIDs.
registerAll(ALL, DELETED, MINE, PENDING, SETS, SHARED_SETS, PUBLIC_SETS, OWNERS, CHANNELS, EDITOR_CHANNELS, EDITOR_OF, ACCOUNT_EDITORS);

// The mock's one pending device code (BCDF-GHJK); an answer uses it up.
/** Device codes waiting for an answer: a registered app's, and the cyex.tv extension's (ADR 0122). */
const pendingDevices = new Map([['BCDFGHJK', () => APPS[0]?.clientId], ['FVRTSNCD', () => 'cyextv-extension']]);

createServer(async (req, res) => {
  const SITE = siteOf(req);
  res.setHeader('access-control-allow-origin', SITE);
  res.setHeader('access-control-allow-credentials', 'true');
  res.setHeader('access-control-allow-headers', 'content-type');
  // PUT: direct uploads go to the mock's storage (ADR 0036).
  res.setHeader('access-control-allow-methods', 'GET, HEAD, POST, PUT, OPTIONS');
  if (req.method === 'OPTIONS') return res.writeHead(204).end();
  const session = OPEN_ENV || /(?:^|;\s*)mock_session=1/.test(req.headers.cookie ?? '');
  setRestoreCookie(/(?:^|;\s*)mock_restore=1/.test(req.headers.cookie ?? ''));
  const url = new URL(req.url ?? '/', BASE);
  const admin = ADMIN_ENV || /(?:^|;\s*)mock_admin=1/.test(req.headers.cookie ?? '');
  // /mock/notify: one new unread notification now (for the header's toasts); the bell's poll picks it up.
  // ?kind=cosmetic.granted for another kind; a kind turned off in Settings → Notifications is skipped, as the API does.
  if (url.pathname === '/mock/notify') {
    const kind = url.searchParams.get('kind') || 'emote.approved';
    if (!noteOff(kind))
      NOTES.unshift({ id: `01JD8XLIVE${String(Date.now()).padStart(16, '0')}`, kind, payload: JSON.stringify({ emote_id: MINE[0].id, name: MINE[0].name, kind: 'paint' }), createdAt: new Date().toISOString(), read: false });
    res.writeHead(200, { 'content-type': 'text/plain' });
    return res.end('ok');
  }
  if (url.pathname === '/mock/admin') {
    const off = url.searchParams.has('off');
    const cookie = off ? 'mock_admin=; Path=/; Max-Age=0' : 'mock_admin=1; Path=/; SameSite=Lax';
    res.writeHead(302, { location: SITE + '/admin', 'set-cookie': cookie });
    return res.end();
  }

  const tw = url.pathname.match(/^\/twitch\/(\d+)\/(\d)x(_static)?\.(?:webp|avif)$/);
  if (tw) {
    const to = twitchUrl(Number(tw[1]), Number(tw[2]), Boolean(tw[3]));
    if (!to) return res.writeHead(404).end();
    // MOCK_LOCAL_IMAGES=1 (the leak test, offline machines): the generated art instead of the CDN.
    if (process.env.MOCK_LOCAL_IMAGES) {
      res.writeHead(200, { 'content-type': 'image/svg+xml', 'cache-control': 'no-store' });
      return res.end(picture(Number(tw[1]), Number(tw[2]), Boolean(tw[3])));
    }
    res.writeHead(302, { location: to, 'cache-control': 'max-age=3600' });
    return res.end();
  }
  const img = url.pathname.match(/^\/emotes\/(\d+)\/(\d)x(_static)?\.(?:webp|avif)$/);
  if (img) {
    res.writeHead(200, { 'content-type': 'image/svg+xml', 'cache-control': 'no-store' });
    return res.end(picture(Number(img[1]), Number(img[2]), Boolean(img[3])));
  }
  const paintArt = url.pathname.match(/^\/cosmetics\/paints\/(sample-mosaic(?:-old)?)\/(?:[124]x|512)\.webp$/);
  if (paintArt) {
    const px = PAINT_LADDER.find(([stem]) => url.pathname.endsWith(`/${stem}.webp`))[2];
    res.writeHead(200, { 'content-type': 'image/png', 'cache-control': 'no-store' });
    return res.end(mosaicPng(px));
  }
  const badgeArt = url.pathname.match(/^\/cosmetics\/badges\/([a-z-]+)\/([124]x|128|256|512|original)\.webp$/);
  if (badgeArt && BADGE_ART[badgeArt[1]]) {
    res.writeHead(200, { 'content-type': 'image/svg+xml', 'cache-control': 'no-store' });
    // `original` is the picture's own size (ORIGINAL_PX in mock/cosmetics.mjs; 96 for uploads made earlier).
    const px = badgeArt[2] === 'original' ? (ORIGINAL_PX[badgeArt[1]] ?? 96) : BADGE_LADDER.find(([stem]) => stem === badgeArt[2])[2];
    return res.end(BADGE_ART[badgeArt[1]](px / 18));
  }
  // MOCK_ANIMATED_COSMETICS badges: a still square, or the same square turning; the animated file
  // answers after MOCK_ANIM_DELAY ms (default 400) and may be cached, as the CDN's would.
  const animArt = url.pathname.match(/^\/cosmetics\/badges\/spin-(\d+)\/(?:[124]x|128|256|512|original)(_static)?\.webp$/);
  if (animArt) {
    const hue = (Number(animArt[1]) * 47) % 360;
    const turn = animArt[2] ? '' : '<animateTransform attributeName="transform" type="rotate" from="0 50 50" to="360 50 50" dur="2s" repeatCount="indefinite"/>';
    const body = `<svg xmlns="http://www.w3.org/2000/svg" width="72" height="72" viewBox="0 0 100 100"><rect width="100" height="100" fill="hsl(${hue},60%,25%)"/><g><rect x="25" y="25" width="50" height="50" rx="6" fill="hsl(${hue},80%,60%)"/>${turn}</g></svg>`;
    const send = () => {
      res.writeHead(200, { 'content-type': 'image/svg+xml', 'cache-control': 'public, max-age=3600' });
      res.end(body);
    };
    return animArt[2] ? send() : void setTimeout(send, Number(process.env.MOCK_ANIM_DELAY ?? 400));
  }
  // An account by a platform user id (ADR 0084); see mock/users.mjs.
  if (url.pathname.startsWith('/v1/users/')) {
    let body = null;
    if (req.method === 'POST') {
      try { body = JSON.parse((await read(req)).toString('utf8') || 'null'); } catch { return json(res, 400, { error: 'bad_request', message: 'The body isn’t JSON.' }); }
    }
    const answer = userRead(req.method, url.pathname, body);
    if (answer) return json(res, answer.status, answer.status === 200 ? restOf(answer.body) : answer.body);
  }
  // The extension's public reads (sets, channels, personal sets); see mock/extension.mjs.
  if (url.pathname.startsWith('/v1/sets/') || url.pathname.startsWith('/v1/channels/') || url.pathname === '/v1/personal-sets/lookup') {
    let body = null;
    if (req.method === 'POST') {
      try { body = JSON.parse((await read(req)).toString('utf8') || 'null'); } catch { return json(res, 400, { error: 'bad_request', message: 'The body isn’t JSON.' }); }
    }
    const answer = extensionRead(req.method, url.pathname, body, url.searchParams);
    if (answer) return json(res, answer.status, answer.status === 200 ? restOf(answer.body) : answer.body);
  }
  if (req.method === 'GET' && url.pathname === '/v1/limits') return json(res, 200, publicLimitsRest());
  const subAge = req.method === 'GET' && url.pathname.match(/^\/v1\/accounts\/([^/]+)\/subscription$/);
  if (subAge) {
    const who = inwardId(decodeURIComponent(subAge[1]));
    const age = statusOf(who).blocked ? null : subscriptionAge(who);
    return age ? json(res, 200, restOf(age)) : json(res, 404, { error: 'not_found', message: 'Not found.' });
  }
  const nameFont = req.method === 'GET' && url.pathname.match(/^\/cosmetics\/fonts\/([a-z]+)\/font\.woff2$/);
  if (nameFont) {
    const file = await readFile(new URL(`../../api/assets/name-fonts/${nameFont[1]}.woff2`, import.meta.url)).catch(() => null);
    res.writeHead(file ? 200 : 404, { 'content-type': 'font/woff2', 'access-control-allow-origin': '*' });
    return res.end(file ?? undefined);
  }
  if (req.method === 'GET' && url.pathname === '/v1/cosmetics') {
    const c = releasedCatalog(admin);
    return json(res, 200, restOf(c));
  }
  if (req.method === 'GET' && url.pathname === '/v1/cosmetics/users') {
    const ids = (url.searchParams.get('ids') ?? '').split(',').filter(Boolean);
    const out = userCosmeticsOut((url.searchParams.get('platform') ?? '').toUpperCase(), ids);
    if (!out) return json(res, 400, { error: 'too_many', message: 'Look up at most 100 users at once.', details: { limit: 100, current: ids.length } });
    return json(res, 200, { users: out.map((u) => ({ platform_user_id: u.platformUserId, badge_id: u.badgeId, paint_id: u.paintId, font_id: u.fontId })) });
  }
  // Direct uploads (ADR 0036): a presigned PUT to the mock's own storage, then finalize. Set
  // MOCK_DIRECT_UPLOADS=0 to answer 501 as a server without a public storage address does.
  if (req.method === 'POST' && url.pathname === '/v1/cosmetics/images/uploads') {
    const body = await read(req);
    if (!session) return json(res, 401, { error: 'signed_out', message: 'Sign in to upload.' });
    if (!admin) return json(res, 403, { error: 'forbidden', message: 'Requires cosmetics.manage.' });
    if (process.env.MOCK_DIRECT_UPLOADS === '0')
      return json(res, 501, { error: 'direct_upload_off', message: 'Direct uploads aren’t available here. Send the picture to POST /v1/cosmetics/images.' });
    let input;
    try { input = JSON.parse(body.toString('utf8')); } catch { input = null; }
    if (!input || typeof input !== 'object') return json(res, 400, { error: 'bad_form', message: 'Send JSON: { kind, size, content_type }.' });
    if (input.kind !== 'badge' && input.kind !== 'paint') return json(res, 400, { error: 'bad_kind', message: 'kind is badge or paint.' });
    if (!DIRECT_TYPES.includes(input.content_type))
      return json(res, 415, { error: 'unsupported_format', message: 'Upload GIF, PNG, APNG, JPEG, WebP or AVIF (content_type image/gif, image/png, image/jpeg, image/webp or image/avif).' });
    if (!Number.isInteger(input.size) || input.size < 1) return json(res, 400, { error: 'bad_form', message: 'size is the file’s length in bytes, at least 1.' });
    const cap = PICTURE_MB[input.kind] * 1024 * 1024;
    if (input.size > cap) return json(res, 413, { error: 'too_large', message: `The file is over ${PICTURE_MB[input.kind]} MB, the most an upload can be.`, details: { limit: cap, current: input.size } });
    const id = `01JD8XUPL${String(100 + DIRECT.size).padStart(17, '0')}`;
    const expires = new Date(Date.now() + 3600_000).toISOString();
    DIRECT.set(id, { kind: input.kind, size: input.size, type: input.content_type, bytes: null, done: false });
    return json(res, 201, { id, kind: input.kind, method: 'PUT', url: `${BASE}/mock-storage/uploads/${id}`,
      headers: { 'content-length': String(input.size), 'content-type': input.content_type }, expires_at: expires });
  }
  const put = url.pathname.match(/^\/mock-storage\/uploads\/([0-9A-Z]+)$/);
  if (req.method === 'PUT' && put) {
    const body = await read(req);
    const up = DIRECT.get(put[1]);
    // As storage does with a presigned URL: only the signed length and type.
    if (!up || body.length !== up.size || req.headers['content-type'] !== up.type) return res.writeHead(403).end();
    up.bytes = body;
    return res.writeHead(200).end();
  }
  const fin = url.pathname.match(/^\/v1\/cosmetics\/images\/uploads\/([0-9A-Z]+)\/finalize$/);
  if (req.method === 'POST' && fin) {
    await read(req);
    if (!session) return json(res, 401, { error: 'signed_out', message: 'Sign in to upload.' });
    if (!admin) return json(res, 403, { error: 'forbidden', message: 'Requires cosmetics.manage.' });
    const up = DIRECT.get(fin[1]);
    if (!up) return json(res, 404, { error: 'not_found', message: 'Not found.' });
    if (up.done) return json(res, 409, { error: 'already_finalized', message: 'This upload was already finalized.' });
    if (!up.bytes) return json(res, 409, { error: 'upload_missing', message: 'Nothing has been uploaded yet. PUT the file to the upload URL, then finalize.' });
    up.done = true;
    return acceptPicture(res, up.kind, up.bytes);
  }
  if (req.method === 'POST' && url.pathname === '/v1/cosmetics/images') {
    const body = await read(req);
    if (!session) return json(res, 401, { error: 'signed_out', message: 'Sign in to upload.' });
    if (!admin) return json(res, 403, { error: 'forbidden', message: 'Requires cosmetics.manage.' });
    const parts = multipart(body, req.headers['content-type']);
    if (!parts) return json(res, 400, { error: 'bad_form', message: 'The form couldn’t be read.' });
    const kind = parts.kind?.data.toString('utf8').trim();
    if (kind === undefined) return json(res, 400, { error: 'bad_form', message: 'Say what it is for: kind=badge or kind=paint.' });
    if (kind !== 'badge' && kind !== 'paint') return json(res, 400, { error: 'bad_kind', message: 'kind is badge or paint.' });
    const file = parts.file?.data;
    if (!file?.length) return json(res, 400, { error: 'bad_form', message: 'Attach the image as `file`.' });
    return acceptPicture(res, kind, file);
  }
  const uploaded = url.pathname.match(/^\/cosmetics\/uploads\/([0-9A-Z]+)\/(?:[124]x|128|256|512|original)(?:_static)?\.(?:webp|avif)$/);
  if (uploaded) {
    const u = UPLOAD_FILES.get(uploaded[1]);
    if (!u) return res.writeHead(404).end();
    res.writeHead(200, { 'content-type': u.mime, 'cache-control': 'no-store' });
    return res.end(u.bytes);
  }
  // Custom profile pictures (ADR 0051): the API's file names, the mock's own SVG art.
  const cav = url.pathname.match(/^\/avatars\/([0-9a-f]{64})\/(\dx)(_static)?\.webp$/);
  if (cav) {
    const svg = avatarArt(cav[1], cav[2], Boolean(cav[3]));
    if (!svg) return res.writeHead(404).end();
    res.writeHead(200, { 'content-type': 'image/svg+xml', 'cache-control': 'public, max-age=31536000, immutable' });
    return res.end(svg);
  }
  if (url.pathname === '/mock/avatars') {
    setAvatarScenario(url.searchParams.get('s') || 'five');
    res.writeHead(200, { 'content-type': 'text/plain' });
    return res.end('ok');
  }
  if (req.method === 'POST' && url.pathname === '/v1/me/avatar') {
    const body = await read(req);
    if (!session) return json(res, 401, { error: 'signed_out', message: 'Sign in to upload.' });
    const out = await uploadAvatar(multipart(body, req.headers['content-type'])?.file);
    return json(res, out.status, out.status === 202 ? restOf(out.body) : out.body);
  }
  if (req.method === 'GET' && url.pathname === '/v1/avatars/users') {
    const ids = (url.searchParams.get('ids') ?? '').split(',').filter(Boolean);
    if (ids.length > 100) return json(res, 400, { error: 'too_many', message: 'Look up at most 100 users at once.', details: { limit: 100, current: ids.length } });
    res.setHeader('cache-control', 'public, max-age=30, s-maxage=60, stale-while-revalidate=600');
    res.setHeader('access-control-allow-origin', '*');
    res.removeHeader('access-control-allow-credentials');
    return json(res, 200, restOf(userAvatars((url.searchParams.get('platform') ?? '').toUpperCase(), ids)));
  }
  // Offline screens (ADR 0093): the scenario switch, the direct upload, what viewers get, and the files.
  if (url.pathname === '/mock/offline-screens') {
    setOfflineScenario(url.searchParams.get('s') || 'ready', url.searchParams.get('upload') || 'ok');
    return res.writeHead(200, { 'content-type': 'text/plain' }).end('ok');
  }
  if (req.method === 'POST' && url.pathname.startsWith('/v1/me/offline-screen/uploads')) {
    const body = await read(req);
    if (!session) return json(res, 401, { error: 'signed_out', message: 'Sign in to upload.' });
    const done = url.pathname.match(/^\/v1\/me\/offline-screen\/uploads\/([0-9A-Z]+)\/finalize$/);
    let input = null;
    try { input = JSON.parse(body.toString('utf8')); } catch { /* answered as a bad form below */ }
    const out = done ? finishScreenUpload(done[1]) : startScreenUpload(input);
    return json(res, out.status, out.status === 202 ? restOf(out.body) : out.body);
  }
  const osPut = url.pathname.match(/^\/mock-storage\/offline\/([0-9A-Z]+)$/);
  if (req.method === 'PUT' && osPut) {
    const status = await storeScreen(req, osPut[1]);
    return status ? res.writeHead(status).end() : undefined;
  }
  const osOf = url.pathname.match(/^\/v1\/offline-screens\/(twitch|kick)\/(\d+)$/);
  if (req.method === 'GET' && osOf) {
    res.setHeader('cache-control', 'public, max-age=30');
    res.setHeader('access-control-allow-origin', '*');
    res.removeHeader('access-control-allow-credentials');
    return json(res, 200, restOf(channelScreen(osOf[1], osOf[2])));
  }
  const osFile = url.pathname.match(/^\/offline-screens\/([0-9A-Z]+)\/(?:(poster|frames)\.webp|\d+\.mp4)$/);
  if (osFile) {
    if (!osFile[2]) return sendClip(req, res);
    const svg = screenArt(osFile[1], osFile[2]);
    if (!svg) return res.writeHead(404).end();
    return res.writeHead(200, { 'content-type': 'image/svg+xml', 'cache-control': 'public, max-age=60' }).end(svg);
  }
  const av = url.pathname.match(/^\/avatars\/(\d+)\.svg$/);
  if (av) {
    res.writeHead(200, { 'content-type': 'image/svg+xml', 'cache-control': 'no-store' });
    return res.end(avatar(Number(av[1])));
  }
  // App sign-in (ADR 0021), as the API answers it: authorize -> the site's /authorize consent page ->
  // consent (cookie) -> the loopback redirect with a code -> token. Codes and tokens are fakes.
  if (url.pathname.startsWith('/v1/auth/app/')) {
    // Registered apps (ADR 0083) choose their own loopback path; only the mock's pending device code is used up by an answer.
    const loopback = (raw) => /^http:\/\/(127\.0\.0\.1|\[::1\])(:\d{1,5})?\/[A-Za-z0-9\-._~/]*$/.test(raw ?? '');
    // A registered https redirect URI of a mock developer app, matched exactly (ADR 0083).
    const registered = (clientId, uri) => APPS.some((a) => a.clientId === clientId && a.redirectUris.includes(uri));
    const back = (redirect, pairs) => `${redirect}${redirect.includes('?') ? '&' : '?'}${new URLSearchParams(pairs)}`;
    if (req.method === 'GET' && url.pathname === '/v1/auth/app/authorize') {
      const p = url.searchParams;
      if (p.get('client_id') !== 'cyex-deck' && !APPS.some((a) => a.clientId === p.get('client_id'))) return json(res, 400, { error: 'unknown_client', message: 'Unknown client_id.' });
      if (!loopback(p.get('redirect_uri')) && !registered(p.get('client_id'), p.get('redirect_uri'))) return json(res, 400, { error: 'bad_redirect_uri', message: 'redirect_uri must be a loopback address or one of the app’s registered https redirect URIs.' });
      const state = p.get('state') ?? '';
      const challenge = p.get('code_challenge') ?? '';
      if (p.get('code_challenge_method') !== 'S256' || !/^[A-Za-z0-9_-]{43}$/.test(challenge) || !state) {
        res.writeHead(303, { location: back(p.get('redirect_uri'), { error: 'invalid_request', error_description: 'Bad request.', ...(state ? { state } : {}) }) });
        return res.end();
      }
      const q = new URLSearchParams({ client_id: p.get('client_id'), redirect_uri: p.get('redirect_uri'), code_challenge: challenge, code_challenge_method: 'S256', state });
      res.writeHead(303, { location: `${SITE}/authorize?${q}` });
      return res.end();
    }
    const SCOPES = {
      'sets.emotes': 'Manage emotes in sets you can edit',
      'channels.active_set': 'Choose which set is active in channels you manage',
      'editors.read': 'See what editors may do in channels you manage',
      'cosmetics.select': 'Choose your cosmetics',
    };
    const deviceClient = (code) => clientOf(pendingDevices.get(code)?.());
    // cyex deck, or a registered developer app (ADR 0083): the shape of /clients/{id} and of the device lookup's `client`.
    const clientOf = (id) => {
      if (id === 'cyex-deck')
        return { clientId: 'cyex-deck', name: 'cyex deck', scopes: Object.entries(SCOPES).map(([k, d]) => ({ id: k, description: d })), builtIn: true, onlyScopes: false, ownerName: null, description: null, homepage: null };
      if (id === 'cyextv-extension')
        return { clientId: id, name: 'cyex.tv extension', scopes: [{ id: 'emotes.favorites', description: 'See and change your favorite emotes' }], builtIn: true, onlyScopes: true, ownerName: null, description: null, homepage: null };
      const app = APPS.find((a) => a.clientId === id);
      if (!app) return null;
      return { clientId: app.clientId, name: app.name, scopes: app.scopes.map((k) => ({ id: k, description: SCOPES[k] })), builtIn: false, onlyScopes: false, ownerName: 'lumen_fox', description: app.description, homepage: app.homepage };
    };
    if (req.method === 'GET' && url.pathname.startsWith('/v1/auth/app/clients/')) {
      const client = clientOf(decodeURIComponent(url.pathname.slice('/v1/auth/app/clients/'.length)));
      if (!client) return json(res, 404, { error: 'unknown_client', message: 'Unknown client_id.' });
      return json(res, 200, client);
    }
    // Device sign-in (RFC 8628): mock codes BCDF-GHJK (the first registered app) and FVRT-SNCD (the cyex.tv extension), each used up by an answer.
    if (req.method === 'GET' && url.pathname === '/v1/auth/app/device/lookup') {
      if (!session) return json(res, 401, { error: 'signed_out', message: 'Sign in on cyex.tv to enter a code.' });
      const code = (url.searchParams.get('user_code') ?? '').replace(/[\s-]/g, '').toUpperCase();
      if (!/^[BCDFGHJKLMNPQRSTVWXZ]{8}$/.test(code)) return json(res, 400, { error: 'bad_request', message: 'That isn’t a valid code.' });
      const client = deviceClient(code);
      if (!client) return json(res, 404, { error: 'device_code_invalid', message: 'That code is expired or already used. Get a new code from the app.' });
      return json(res, 200, { userCode: `${code.slice(0, 4)}-${code.slice(4)}`, client, scopes: client.scopes });
    }
    if (req.method === 'POST' && url.pathname === '/v1/auth/app/device/approve') {
      if (!session) return json(res, 401, { error: 'signed_out', message: 'Sign in on cyex.tv to enter a code.' });
      const body = JSON.parse((await read(req)).toString('utf8') || '{}');
      const code = String(body.userCode).replace(/[\s-]/g, '').toUpperCase();
      const client = deviceClient(code);
      if (!client) return json(res, 404, { error: 'device_code_invalid', message: 'That code is expired or already used. Get a new code from the app.' });
      if (body.allow && !Array.isArray(body.scopes)) return json(res, 400, { error: 'invalid_request', message: 'Reload the page and try again.' });
      pendingDevices.delete(code);
      return json(res, 200, { allowed: !!body.allow, clientName: client.name });
    }
    if (req.method === 'POST' && url.pathname === '/v1/auth/app/consent') {
      if (!session) return json(res, 401, { error: 'signed_out', message: 'Sign in on cyex.tv to allow an app.' });
      const body = JSON.parse((await read(req)).toString('utf8') || '{}');
      if (body.clientId !== 'cyex-deck' && !APPS.some((a) => a.clientId === body.clientId)) return json(res, 400, { error: 'unknown_client', message: 'Unknown client_id.' });
      if (!loopback(body.redirectUri) && !registered(body.clientId, body.redirectUri)) return json(res, 400, { error: 'bad_redirect_uri', message: 'redirect_uri must be a loopback address or one of the app’s registered https redirect URIs.' });
      const location = body.allow
        ? back(body.redirectUri, { code: `mockcode${String(Date.now()).padStart(35, '0')}`, state: body.state ?? '' })
        : back(body.redirectUri, { error: 'access_denied', state: body.state ?? '' });
      return json(res, 200, { location });
    }
    if (req.method === 'POST' && url.pathname === '/v1/auth/app/token') {
      const form = new URLSearchParams((await read(req)).toString('utf8'));
      if (form.get('client_id') !== 'cyex-deck') return json(res, 401, { error: 'invalid_client', error_description: 'Unknown client_id.', message: 'Unknown client_id.' });
      const grant = form.get('grant_type');
      if (grant !== 'authorization_code' && grant !== 'refresh_token') return json(res, 400, { error: 'unsupported_grant_type', error_description: 'grant_type must be authorization_code or refresh_token.', message: 'grant_type must be authorization_code or refresh_token.' });
      const fake = () => `mock${Math.random().toString(36).slice(2).padEnd(39, '0')}`.slice(0, 43);
      return json(res, 200, { access_token: fake(), token_type: 'Bearer', expires_in: 3600, refresh_token: fake(), scope: 'sets.emotes cosmetics.select' });
    }
    if (req.method === 'POST' && url.pathname === '/v1/auth/app/revoke') return res.writeHead(200).end();
  }
  if (req.method === 'GET' && /^\/v1\/auth\/(twitch|kick|discord)\/login$/.test(url.pathname)) {
    // The fake sign-in: linking from the account settings adds that platform's fake identity.
    // Discord is identity only: no channel comes with it.
    if (url.searchParams.get('link') === 'true' && !IDENTITIES.some((i) => i.platform === 'KICK') && url.pathname.includes('kick'))
      IDENTITIES.push({ platform: 'KICK', platformUserId: '4815162', login: 'lumen_fox', displayName: 'lumen_fox', avatar: null });
    if (url.searchParams.get('link') === 'true' && !IDENTITIES.some((i) => i.platform === 'DISCORD') && url.pathname.includes('discord'))
      IDENTITIES.push({ platform: 'DISCORD', platformUserId: '80351110224678912', login: 'lumenfox', displayName: 'Lumen Fox', avatar: null });
    const back = url.searchParams.get('return_to') ?? '/';
    // A deleted account within its 30 days lands on /restore with a restore-only cookie.
    if (PENDING_DELETION) {
      res.writeHead(302, { location: SITE + '/restore', 'set-cookie': 'mock_restore=1; Path=/; HttpOnly; SameSite=Lax' });
      return res.end();
    }
    res.writeHead(302, { location: SITE + (back.startsWith('/') ? back : '/'), 'set-cookie': 'mock_session=1; Path=/; HttpOnly; SameSite=Lax' });
    return res.end();
  }
  if (req.method === 'POST' && url.pathname === '/v1/auth/token/export') {
    if (!session) return json(res, 401, { error: 'signed_out', message: 'Sign in to use this.' });
    const t = mintConsoleToken();
    res.writeHead(200, { 'content-type': 'application/json', 'cache-control': 'no-store' });
    return res.end(JSON.stringify({ token: t.token, token_type: t.tokenType, expires_at: t.expiresAt, session_id: t.sessionId }));
  }
  if (req.method === 'POST' && url.pathname === '/v1/auth/logout') {
    endConsoleToken();
    res.writeHead(204, { 'set-cookie': ['mock_session=; Path=/; Max-Age=0', 'mock_restore=; Path=/; Max-Age=0'] });
    return res.end();
  }
  // A route that never answers, for timeout checks.
  if (req.method === 'GET' && (url.pathname === '/health' || url.pathname === '/health/ready')) return res.writeHead(200, { 'content-type': 'application/json' }).end('{"status":"ok"}');
  // The visit beacon (ADR 0072): seen, nothing said back; the mock counts nothing.
  if (req.method === 'POST' && url.pathname === '/v1/visit') return res.writeHead(204).end();
  if (req.method === 'GET' && url.pathname === '/v1/meta') return res.writeHead(200, { 'content-type': 'application/json', 'x-cyex-api-version': META.api_version }).end(JSON.stringify(META));
  if (url.pathname === '/mock/hang') return;
  if (req.method === 'POST' && url.pathname === '/v1/emotes') {
    // UTF-8, as the API reads it: names in any script and emoji arrive whole.
    const body = await read(req);
    const raw = body.toString('utf8');
    // The file's SHA-256, as the API keys files: the same bytes again are "the same file".
    const fileBytes = multipart(body, req.headers['content-type'])?.file?.data;
    const fileSha = fileBytes?.length ? createHash('sha256').update(fileBytes).digest('hex') : null;
    if (!session) return json(res, 401, { error: 'signed_out', message: 'Sign in to upload.' });
    const field = (k) => raw.match(new RegExp(`name="${k}"\\r\\n\\r\\n([^\\r]*)`))?.[1];
    const name = field('name') ?? 'upload';
    // Names that stand in for the API's refusals, to see how the upload form explains them.
    // Never answers (the request is read, then left open), to see the stall timeout and Cancel.
    if (name === 'hang') return;
    if (name === 'blocked') return json(res, 422, { error: 'blocked', message: 'This image can’t be uploaded to cyex.tv.' });
    if (name === 'ratelimited') return json(res, 429, { error: 'rate_limited', message: 'That’s a lot of uploads. Try again in an hour.' });
    if (name === 'toobig') return json(res, 413, { error: 'too_large', message: 'The file is over 8 MB, the most an upload can be.', details: { limit: 8 * 1024 * 1024, current: 9 * 1024 * 1024 } });
    if (name === 'broken') return json(res, 422, { error: 'invalid_image', message: 'That file isn’t a valid image. Try a PNG, GIF, WebP or JPEG that opens elsewhere.' });
    // The duplicate check (owner decision 2026-12-11). The names `lookalike` and `duplicate`, or the
    // MOCK_SIMILAR switch (`close`: 90% or more like emotes of others, asked once; `same`: identical
    // to one), stand in for it. `upload_anyway=true` goes past `close`, never past `same`.
    const similarMode = name === 'lookalike' ? 'close' : name === 'duplicate' ? 'same' : process.env.MOCK_SIMILAR;
    // The flags, as the API reads them (POST /v1/emotes): true/1/on, false/0/off/empty.
    const flag = (k) => {
      const v = (field(k) ?? '').trim().toLowerCase();
      if (['true', '1', 'on'].includes(v)) return true;
      if (['false', '0', 'off', ''].includes(v)) return false;
      return null;
    };
    const flags = { zeroWidth: flag('zero_width'), private: flag('private'), nsfw: flag('nsfw'), keep: flag('keep_unlisted') };
    const anyway = flag('upload_anyway');
    if (anyway === null) return json(res, 400, { error: 'bad_form', message: 'A flag is true or false.' });
    if (Object.values(flags).includes(null)) return json(res, 400, { error: 'bad_form', message: 'A flag is true or false.' });
    // NSFW emotes aren't allowed; `nsfw=false` is still taken (ADR 0020, amendment 2026/11/22).
    if (flags.nsfw) return json(res, 400, { error: 'nsfw_not_allowed', message: NSFW_REFUSAL });
    flags.nsfw = false;
    const keep = flags.keep;
    delete flags.keep;
    const visField = (field('visibility') ?? '').trim().toLowerCase();
    if (visField && !['public', 'unlisted', 'private'].includes(visField)) return json(res, 400, { error: 'bad_form', message: 'Visibility is public or private.' });
    // Every upload starts unlisted and in review (ADR 0039): the owner only makes it private, `public`
    // means "not private", and `unlisted` is for staff (the mock admin).
    if (visField === 'unlisted' && !admin) return json(res, 400, { error: 'bad_visibility', message: UNLISTED_REFUSAL });
    const visibility = visField === 'private' || (!visField && flags.private) ? 'PRIVATE' : 'UNLISTED';
    if (field('private') !== undefined && visField && flags.private !== (visField === 'private'))
      return json(res, 400, { error: 'bad_form', message: 'visibility and private say different things.' });
    flags.private = visibility === 'PRIVATE';
    // Upload as (ADR 0014): an account where you hold EMOTE_UPLOAD on every set owns it.
    const ownerId = inwardId((field('owner_id') ?? '').trim());
    const forOther = ownerId && ownerId !== ME_ID;
    if (forOther && !emoteGrant(ownerId, 'EMOTE_UPLOAD'))
      return json(res, 403, { error: 'forbidden', message: 'You can upload for another account only as its editor with the upload permission on every set.' });
    // At most pending_emotes of the owner's emotes wait for review (upload.rs).
    const cap = limitOf(forOther ? ownerId : ME_ID, 'pending_emotes');
    if (name === 'toomanypending' || pendingOf(forOther ? ownerId : ME_ID) >= cap) {
      const waiting = cap === 1 ? '1 emote' : `${cap} emotes`;
      return json(res, 409, { error: 'too_many_pending', message: forOther
        ? `That account has ${waiting} waiting for review. Upload more once some are reviewed.`
        : `You have ${waiting} waiting for review. Upload more once some are reviewed.`, details: { limit: cap, current: cap } });
    }
    // Keep unlisted (ADR 0041, amendment 2): only when the owner has instant approval.
    const ownerKey = forOther ? ownerId : ME_ID;
    if (keep && !karmaOf(ownerKey).instantApproval)
      return json(res, 403, { error: 'keep_unlisted_not_allowed', message: 'Only accounts with instant approval can keep an upload unlisted. Upload it normally and it goes to review.' });
    // A seasonal version (ADR 0063): both fields or neither, public, never kept unlisted; the
    // permit's refusals follow MOCK_SEASONAL_PERMIT. The link waits in review for the emote.
    const sSeason = (field('seasonal_season') ?? '').trim();
    const sOriginal = inwardId((field('seasonal_original') ?? '').trim());
    if (sSeason || sOriginal) {
      if (!sSeason || !sOriginal || keep || visibility === 'PRIVATE' || visField === 'unlisted')
        return json(res, 400, { error: 'bad_seasonal_upload', message: 'A seasonal version needs a season and an original, and is uploaded public.' });
      const season = seasonByKey(sSeason);
      if (!season || season.retired) return json(res, 400, { error: 'unknown_season', message: 'Pick one of the seasons listed.' });
      const orig = seasonalEmote(sOriginal);
      if (!orig || orig.state !== 'APPROVED') return json(res, 400, { error: 'bad_seasonal_upload', message: 'The original isn’t an emote you can see.' });
      if (!admin && process.env.MOCK_SEASONAL_PERMIT === 'new') return json(res, 403, { error: 'account_too_new', message: 'Accounts can suggest seasonal versions once they are 14 days old.' });
      if (!admin && process.env.MOCK_SEASONAL_PERMIT === 'standing') return json(res, 403, { error: 'not_in_good_standing', message: 'Your account can’t suggest seasonal versions right now.' });
    }
    if (similarMode === 'same' || (similarMode === 'close' && !anyway)) {
      const others = ALL.filter((e) => e.state === 'APPROVED' && e.owner && e.owner.id !== ME_ID && e.host).slice(0, 3);
      const matches = restOf(others.map((emote, i) => ({ emote, similarity: similarMode === 'same' ? 100 : [94, 91, 90][i] })));
      return similarMode === 'same'
        ? json(res, 409, { error: 'duplicate_emote', message: 'This image is already an emote on cyex.tv, so it can’t be uploaded again.', matches })
        : json(res, 409, { error: 'looks_like_existing', message: 'This looks like an existing emote. Upload it anyway if it is your own work.', matches });
    }
    await new Promise((r) => setTimeout(r, 700)); // long enough to see the progress
    const owner = forOther ? EDITOR_OF.find((g) => g.account.id === ownerId).account : ME_SUMMARY;
    const e = emote(700 + nextUpload(), owner, 'PENDING');
    e.name = name;
    e.flags = { ...flags, wide: false };
    e.visibility = visibility;
    e.tags = (field('tags') ?? '').split(',').map((t) => t.trim().toLowerCase()).filter(Boolean);
    e.host = '';
    e.files = [];
    e.processing = 'PROCESSING';
    e.createdAt = new Date().toISOString();
    karmaUploaded(ownerKey);
    // Kept unlisted: usable now, its listing not asked for, out of the queue. Otherwise instant
    // approval lists it now (personal use still waits).
    if (keep) Object.assign(e, { state: 'APPROVED', approvals: { publicListing: 'PENDING', personalUse: 'PENDING', listingRequested: false } });
    else if (karmaOf(ownerKey).instantApproval && !sSeason) Object.assign(e, { state: 'APPROVED', visibility: e.visibility === 'PRIVATE' ? 'PRIVATE' : 'PUBLIC', approvals: { publicListing: 'APPROVED', personalUse: 'PENDING', listingRequested: true } });
    if (forOther && e.state === 'PENDING') PENDING.unshift(e);
    else if (forOther) ALL.unshift(e);
    else MINE.unshift(e);
    if (fileSha) (FILE_EMOTES[fileSha] ??= []).push(e);
    if (sSeason) addLink({ seasonId: seasonByKey(sSeason).id, versionId: e.id, originalId: sOriginal, creator: ME_SUMMARY, source: 'UPLOAD' });
    // The worker "finishes" the files a few seconds later.
    setTimeout(() => {
      Object.assign(e, { host: emote(700).host, files: emote(700).files, processing: 'READY' });
      e.flags.wide = wideOf(e);
    }, Number(process.env.MOCK_EMOTE_DELAY ?? 6000));
    return json(res, 202, uploadReply(e, 'emote', e.state?.toLowerCase() ?? 'pending'));
  }
  // GraphQL over GET (ADR 0035): queries only, persisted queries by hash, never the cookie.
  if ((req.method === 'GET' || req.method === 'HEAD') && url.pathname === '/v1/gql' && (url.searchParams.has('query') || url.searchParams.has('extensions'))) {
    const got = getRequest(url.searchParams);
    if (!got.request) {
      res.writeHead(got.status, { 'content-type': 'application/json', 'cache-control': 'no-store', ...(got.status === 405 ? { allow: 'POST' } : {}) });
      return res.end(helpNames(JSON.stringify(got.body)));
    }
    try {
      const body = got.request;
      if (body.variables) body.variables = inward(body.variables);
      const out = pruneAnswer(body.query, withFileUrls(answer(body, false, false)));
      res.writeHead(200, { 'content-type': 'application/json', 'cache-control': out?.errors ? 'no-store' : 'public, max-age=30, stale-while-revalidate=60', vary: 'authorization' });
      return res.end(helpNames(JSON.stringify(outward(out))));
    } catch (e) {
      return json(res, 400, { data: null, errors: [{ message: String(e?.message ?? e), extensions: { code: 'bad_request' } }] });
    }
  }
  if (req.method === 'POST' && url.pathname === '/v1/gql') {
    const raw = (await read(req)).toString('utf8');
    // A malformed request (bad JSON, no query, a batch) gets an error, never a crashed mock.
    try {
      const body = JSON.parse(raw || '{}');
      if (typeof body?.query !== 'string') return json(res, 400, { data: null, errors: [{ message: 'Send one query.', extensions: { code: 'bad_request' } }] });
      if (body.variables) body.variables = inward(body.variables);
      const out = answer(body, session, admin);
      if (out?._cookie) {
        res.setHeader('set-cookie', out._cookie);
        delete out._cookie;
      }
      return json(res, 200, pruneAnswer(body.query, withFileUrls(out)));
    } catch (e) {
      return json(res, 400, { data: null, errors: [{ message: String(e?.message ?? e), extensions: { code: 'bad_request' } }] });
    }
  }
  res.writeHead(404).end();
}).listen(PORT, process.env.MOCK_HOST ?? 'localhost', () => console.log(`mock api on ${BASE}${OPEN_ENV ? ' (open: everyone is staff)' : ADMIN_ENV ? ' (admin)' : ''}${linkedNote().length ? `; linked for the extension: ${linkedNote().join(', ')}` : ''}`));

// The REST API's JSON: snake_case keys and lower-case enum values (the GraphQL shapes are camelCase
// with upper-case enums).
const REST_ENUM_KEYS = new Set(['kind', 'shape', 'format', 'state', 'visibility', 'processing', 'publicListing', 'personalUse', 'fallbackPlatform']);
/** What both upload routes add to their object: `state` and `limits_used` (crates/shared/src/upload.rs). */
const UPLOAD_LIMITS = { emote: { max_bytes: 8 * 1024 * 1024, max_side: 1000, max_frames: 1000 }, badge: { max_bytes: 24 * 1024 * 1024, max_side: 2048, max_frames: 500 }, paint: { max_bytes: 8 * 1024 * 1024, max_side: 4096, max_frames: 500 } };
function uploadReply(x, kind, state) {
  const body = restOf(x);
  // An emote already has its review `state`; a picture gets `processing` or `ready`.
  if (kind !== 'emote') body.state = state;
  body.limits_used = { kind, ...UPLOAD_LIMITS[kind] };
  return body;
}

function restOf(x, key = '') {
  return withFileUrls(restShape(x, key));
}

function restShape(x, key = '') {
  if (Array.isArray(x)) return x.map((v) => restShape(v, key));
  if (x && typeof x === 'object') {
    return Object.fromEntries(Object.entries(x).map(([k, v]) => [k.replace(/[A-Z]/g, (m) => '_' + m.toLowerCase()), restShape(v, k)]));
  }
  return typeof x === 'string' && REST_ENUM_KEYS.has(key) && /^[A-Z_]+$/.test(x) ? x.toLowerCase() : x;
}

// Cuts an answer down to what the query selected, as a GraphQL server does: the mock's objects carry
// more than any one query asks for.
function prune(value, sets, frags) {
  if (Array.isArray(value)) return value.map((v) => prune(v, sets, frags));
  if (value === null || typeof value !== 'object' || !sets.length) return value;
  const fields = new Map();
  const collect = (set) => {
    for (const sel of set.selections) {
      if (sel.kind === Kind.FIELD) {
        const key = sel.alias?.value ?? sel.name.value;
        const f = fields.get(key) ?? { name: sel.name.value, sets: [] };
        if (sel.selectionSet) f.sets.push(sel.selectionSet);
        fields.set(key, f);
      } else if (sel.kind === Kind.INLINE_FRAGMENT) collect(sel.selectionSet);
      else if (frags.has(sel.name.value)) collect(frags.get(sel.name.value));
    }
  };
  sets.forEach(collect);
  const out = {};
  for (const [key, f] of fields) {
    const src = key in value ? value[key] : value[f.name];
    if (src !== undefined) out[key] = prune(src, f.sets, frags);
  }
  return out;
}
function pruneAnswer(query, out) {
  if (!out?.data || typeof out.data !== 'object') return out;
  const doc = parse(query);
  const frags = new Map(doc.definitions.filter((d) => d.kind === Kind.FRAGMENT_DEFINITION).map((d) => [d.name.value, d.selectionSet]));
  const op = doc.definitions.find((d) => d.kind === Kind.OPERATION_DEFINITION);
  return op ? { ...out, data: prune(out.data, [op.selectionSet], frags) } : out;
}

/** The most MB a picture of each kind may have (crates/media config). */
const PICTURE_MB = { badge: 24, paint: 8 };
/** The checks and answer of a badge or paint picture upload, multipart or direct (ADR 0036). */
function acceptPicture(res, kind, file) {
  if (file.length > PICTURE_MB[kind] * 1024 * 1024) return json(res, 413, { error: 'too_large', message: `The file is over ${PICTURE_MB[kind]} MB, the most an upload can be.` });
  // The uploaded picture itself is kept and served back (as the worker's files would be), so what
  // was uploaded is what the site shows. The checks are the API's (cosmetics::check_dimensions).
  const probe = probeImage(file);
  if (!probe) return json(res, 415, { error: 'unsupported_format', message: 'Use a GIF, PNG, APNG, JPEG, WebP or AVIF.' });
  if (probe.broken) return json(res, 422, { error: 'invalid_image', message: 'That file isn’t a valid image.' });
  if (kind === 'badge' && !(probe.width === probe.height && probe.width >= 72))
    return json(res, 422, { error: 'bad_dimensions', message: 'Badge pictures are square and at least 72×72 px.' });
  if (kind === 'paint' && probe.height < 64) return json(res, 422, { error: 'bad_dimensions', message: 'Paint pictures are at least 64 px tall.' });
  if (kind === 'paint' && probe.width > probe.height * 8) return json(res, 422, { error: 'bad_dimensions', message: 'Paint pictures are at most 8 times as wide as they are tall (8:1).' });
  // The real POST answers in the REST shape, and the same bytes give the same picture again
  // (the API keys pictures by kind and SHA-256), already ready.
  const sha = createHash('sha256').update(file).digest('hex');
  const key = `${kind}:${sha}`;
  const again = UPLOADED.get(key);
  if (again) return json(res, 202, uploadReply(again, kind, again.ready ? 'ready' : 'processing'));
  const id = `01JD8XIMG${String(100 + nextCosmeticSeq()).padStart(17, '0')}`;
  // A badge's original is its own size, at most 512 px (bigger is scaled down to 512).
  const fit = Math.min(1, 512 / Math.max(probe.width, probe.height));
  const files = kind === 'badge' ? ladderFiles(probe.animated, file.length, BADGE_LADDER, [Math.round(probe.width * fit), Math.round(probe.height * fit)]) : PAINT_LADDER.flatMap(([stem, scale, px]) => {
    const h = Math.min(px, probe.height); // never above the original
    const w = Math.round((probe.width / probe.height) * h);
    return (probe.animated ? [false, true] : [false]).map((still) => ({ name: `${stem}${still ? '_static' : ''}.webp`, format: 'WEBP', scale, width: w, height: h, size: file.length, isStatic: still }));
  });
  UPLOAD_FILES.set(id, { bytes: file, mime: probe.mime });
  const img = { id, kind: kind.toUpperCase(), host: `${BASE}/cosmetics/uploads/${id}`, animated: probe.animated, width: probe.width, height: probe.height,
    ready: false, files: [], createdAt: new Date().toISOString() };
  C_IMAGES.push(img);
  UPLOADED.set(key, img);
  // The files are "made" a moment later, as the worker would.
  setTimeout(() => Object.assign(img, { ready: true, files }), Number(process.env.MOCK_IMAGE_DELAY ?? 2000));
  return json(res, 202, uploadReply(img, kind, 'processing'));
}

/** Direct uploads by ID (ADR 0036), and the types they may declare. */
const DIRECT = new Map();
const DIRECT_TYPES = ['image/png', 'image/gif', 'image/webp', 'image/avif', 'image/jpeg'];

function json(res, status, body) {
  res.writeHead(status, { 'content-type': 'application/json' });
  res.end(helpNames(JSON.stringify(outward(body))));
}
