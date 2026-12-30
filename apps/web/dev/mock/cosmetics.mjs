// Mock API: cosmetics. See ../mock-api.mjs.
import { readFileSync } from 'node:fs';
import { BASE, HELP, ME_ID, ME_SUMMARY, OTHERS, linkedChatter } from './config.mjs';
import { flagsOn } from './editors.mjs';
import { SHOP_ITEMS } from './shop.mjs';
import { publicAccount } from './directory.mjs';
import { dropEventCosmetic } from './admin-events.mjs';
import { err } from './sets.mjs';
import { subscribedNow, subscriptionEndsAt } from './subscription.mjs';

// ---- Chat cosmetics (ADR 0015) ----------------------------------------------------------
// SAMPLE DATA ONLY: two made-up badges (simple SVG drawn here) and three sample paints, so the
// site can be built before any real cosmetics exist. Pictures are served by this mock as SVG under
// /cosmetics/badges/<key>/<file>.webp on the badge size ladder (1x, 2x, 4x, 128, 256, 512); the
// star is a picture made before the ladder (1x, 2x and 4x only) until "Make larger sizes"
// (remakeCosmeticImage) fills it in. Uploaded badge and paint pictures (POST /v1/cosmetics/images)
// are kept as sent and served back at /cosmetics/uploads/<id>/<file>[_static].webp: the same bytes
// for every size (nothing is transcoded here), so a paint made in the studio shows its own render.
// Operations are recognised by their root field; arguments are
// read from variables named like the arguments ($id, $input, $badgeId, $paintId, $ownerId,
// $accountId, $kind, $cosmeticId, $platform, $userIds, $reason, $page, $perPage).
export const BADGE_ART = {
  'sample-star': (k) => `<svg xmlns="http://www.w3.org/2000/svg" width="${18 * k}" height="${18 * k}" viewBox="0 0 18 18"><circle cx="9" cy="9" r="8.5" fill="hsl(268 70% 55%)"/><path d="M9 3.2l1.7 3.6 3.9.5-2.9 2.7.8 3.9L9 12l-3.5 1.9.8-3.9-2.9-2.7 3.9-.5z" fill="hsl(46 95% 62%)"/></svg>`,
  'sample-shield': (k) => `<svg xmlns="http://www.w3.org/2000/svg" width="${18 * k}" height="${18 * k}" viewBox="0 0 18 18"><path d="M9 1l7 2.6v5c0 4.2-3 7.3-7 8.4-4-1.1-7-4.2-7-8.4v-5z" fill="hsl(160 60% 38%)"/><path d="M5.6 9.2l2.3 2.3 4.6-4.7" fill="none" stroke="#fff" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"/></svg>`,
  'sample-ring': (k) => `<svg xmlns="http://www.w3.org/2000/svg" width="${18 * k}" height="${18 * k}" viewBox="0 0 18 18"><circle cx="9" cy="9" r="8.5" fill="hsl(200 80% 45%)"/><circle cx="9" cy="9" r="5.2" fill="none" stroke="hsl(46 95% 62%)" stroke-width="1.6"/><circle cx="9" cy="9" r="2" fill="#fff"/></svg>`,
  'sample-crest': (k) => `<svg xmlns="http://www.w3.org/2000/svg" width="${18 * k}" height="${18 * k}" viewBox="0 0 18 18"><rect x=".5" y=".5" width="17" height="17" rx="3.5" fill="hsl(350 70% 48%)"/><path d="M9 3l5 3v4.5L9 15l-5-4.5V6z" fill="none" stroke="#fff" stroke-width="1.1"/><path d="M9 6l2.4 1.5v2.4L9 11.4 6.6 9.9V7.5z" fill="hsl(46 95% 62%)"/></svg>`,
};
export const C_TIME = '2026-11-17T12:00:00.000Z';
// The badge size ladder (crates/media Profile::BADGE): file stem, scale and px.
export const BADGE_LADDER = [['1x', 1, 18], ['2x', 2, 36], ['4x', 4, 72], ['128', 7, 128], ['256', 14, 256], ['512', 28, 512]];
// `original`: the picture at its real size (up to 512 px; a bigger upload is scaled down to 512), kept
// beside the ladder (crates/media Profile::BADGE `original`). `null` for a picture made before it.
export const ladderFiles = (animated = false, size = 300, sizes = BADGE_LADDER, original = null) =>
  [...sizes.map(([stem, scale, px]) => [stem, scale, px, px]), ...(original ? [['original', Math.round(Math.max(original[0], original[1]) / 18), original[0], original[1]]] : [])].flatMap(([stem, scale, w, h]) =>
    (animated ? [false, true] : [false]).map((still) => ({ name: `${stem}${still ? '_static' : ''}.webp`, format: 'WEBP', scale, width: w, height: h, size, isStatic: still })));
// The sample badges have originals of different sizes (the picture's own pixels, at most 512): the star
// has none (made before originals), the shield is 72 px, the ring 256 px and the crest 512 px.
export const ORIGINAL_PX = { 'sample-shield': 72, 'sample-ring': 256, 'sample-crest': 512 };
const cImage = (key, kind = 'BADGE', full = true) => ({
  id: `01JD8XIMG${key.replace(/[^a-z]/g, '').toUpperCase().padEnd(17, '0').slice(0, 17)}`,
  kind, host: `${BASE}/cosmetics/${kind === 'BADGE' ? 'badges' : 'paints'}/${key}`, animated: false,
  width: ORIGINAL_PX[key] ?? 512, height: ORIGINAL_PX[key] ?? 512, ready: true, createdAt: C_TIME,
  files: ladderFiles(false, 300, full ? BADGE_LADDER : BADGE_LADDER.slice(0, 3), ORIGINAL_PX[key] ? [ORIGINAL_PX[key], ORIGINAL_PX[key]] : null),
});
// The paint size ladder (crates/media Profile::PAINT): 64, 128, 256 and 512 px tall, 4:1 here.
export const PAINT_LADDER = [['1x', 1, 64], ['2x', 2, 128], ['4x', 4, 256], ['512', 8, 512]];
const paintFiles = (animated = false, size = 3000, sizes = PAINT_LADDER) =>
  sizes.flatMap(([stem, scale, px]) =>
    (animated ? [false, true] : [false]).map((still) => ({ name: `${stem}${still ? '_static' : ''}.webp`, format: 'WEBP', scale, width: px * 4, height: px, size, isStatic: still })));
const pImage = (key, full = true) => ({
  id: `01JD8XIMG${key.replace(/[^a-z]/g, '').toUpperCase().padEnd(17, '0').slice(0, 17)}`,
  kind: 'PAINT', host: `${BASE}/cosmetics/paints/${key}`, animated: false, width: 2048, height: 512, ready: true, createdAt: C_TIME,
  files: paintFiles(false, 3000, full ? PAINT_LADDER : PAINT_LADDER.slice(0, 3)),
});
export const UPLOADED = new Map(); // SHA-256 of an uploaded file -> its picture
export const C_IMAGES = [cImage('sample-star', 'BADGE', false), cImage('sample-shield'), pImage('sample-mosaic'), pImage('sample-mosaic-old', false), cImage('sample-ring'), cImage('sample-crest')];
export const BADGES = [
  { id: '01JD8XBDG000000000000000001', name: 'Sample: Early', tooltip: 'Sample badge (mock data)', image: C_IMAGES[0], createdAt: '2026-09-02T12:00:00.000Z', updatedAt: C_TIME, requiresSubscription: false },
  { id: '01JD8XBDG000000000000000002', name: 'Sample: Helper', tooltip: 'Sample badge (mock data)', image: C_IMAGES[1], createdAt: C_TIME, updatedAt: C_TIME, requiresSubscription: false },
  { id: '01JD8XBDG000000000000000003', name: 'Sample: Ring', tooltip: 'Sample badge, 256 px original (mock data)', image: C_IMAGES[4], createdAt: C_TIME, updatedAt: C_TIME, requiresSubscription: false },
  // Subscriber-only (ADR 0047): the signed-in account owns it but isn't a subscriber, so it shows locked.
  { id: '01JD8XBDG000000000000000004', name: 'Sample: Crest', tooltip: 'Sample badge, 512 px original (mock data)', image: C_IMAGES[5], createdAt: C_TIME, updatedAt: C_TIME, requiresSubscription: true },
];
// MOCK_ANIMATED_COSMETICS=n adds n animated badges (spin-1 to spin-n), to watch a page full of
// animations load: stills first, at most a few animations at a time (ADR 0058).
for (let i = 1; i <= Number(process.env.MOCK_ANIMATED_COSMETICS ?? 0); i++) {
  const key = `spin-${i}`;
  const image = { ...cImage(key), id: `01JD8XIMGANIM${String(i).padStart(14, '0')}`, animated: true, files: ladderFiles(true, 300, BADGE_LADDER, [512, 512]) };
  C_IMAGES.push(image);
  BADGES.push({ id: `01JD8XBDGANIM${String(i).padStart(14, '0')}`, name: `Animated ${i}`, tooltip: 'Animated sample badge (mock data)', image, createdAt: C_TIME, updatedAt: C_TIME, requiresSubscription: false });
}

const paintOf = (id, name, kind, rest) => ({ id, name, kind, angle: 90, repeat: false, shape: 'CIRCLE', color: null, stops: [], shadows: [], image: null, createdAt: C_TIME, updatedAt: C_TIME, requiresSubscription: false, ...rest });
export const PAINTS = [
  paintOf('01JD8XPNT000000000000000001', 'Sample Sunset', 'LINEAR_GRADIENT', { angle: 90, color: '#FF7A45',
    stops: [{ at: 0, color: '#FF7A45' }, { at: 0.5, color: '#FF3D7F' }, { at: 1, color: '#8F5BFF' }] }),
  paintOf('01JD8XPNT000000000000000002', 'Sample Aurora', 'RADIAL_GRADIENT', { shape: 'ELLIPSE', color: '#3DDC97', requiresSubscription: true,
    stops: [{ at: 0, color: '#3DDC97' }, { at: 0.6, color: '#3BA7FF' }, { at: 1, color: '#7B61FF' }] }),
  // Ember and the old mosaic are older than the rest, so the release filter has months to offer.
  paintOf('01JD8XPNT000000000000000003', 'Sample Ember', 'LINEAR_GRADIENT', { angle: 45, createdAt: '2026-10-03T12:00:00.000Z', repeat: true, color: '#FFB020',
    stops: [{ at: 0, color: '#FFB020' }, { at: 0.25, color: '#FF5A1F' }, { at: 0.5, color: '#FFB020' }],
    shadows: [{ x: 0, y: 1, radius: 2, color: '#00000099' }] }),
  // Picture paints: the mock draws their pictures as PNGs of the file's own height with detail that
  // scales with it, so a file too small for where it is drawn looks soft. The second is made
  // before the 512 px size (Make larger sizes).
  paintOf('01JD8XPNT000000000000000004', 'Sample Mosaic', 'IMAGE', { color: '#FF7A45', image: C_IMAGES[2] }),
  paintOf('01JD8XPNT000000000000000005', 'Sample Mosaic (old)', 'IMAGE', { color: '#3BA7FF', createdAt: '2026-09-20T12:00:00.000Z', image: C_IMAGES[3] }),
  // Not owned by anyone: the shop's cart items (dev/mock/shop.mjs).
  paintOf('01JD8XPNT000000000000000006', 'Sample Dusk', 'LINEAR_GRADIENT', { angle: 120, color: '#7B61FF',
    stops: [{ at: 0, color: '#7B61FF' }, { at: 1, color: '#FF5A1F' }] }),
  paintOf('01JD8XPNT000000000000000007', 'Sample Mint', 'LINEAR_GRADIENT', { angle: 60, color: '#3DDC97',
    stops: [{ at: 0, color: '#3DDC97' }, { at: 1, color: '#3BA7FF' }] }),
  paintOf('01JD8XPNT000000000000000008', 'Sample Rose', 'LINEAR_GRADIENT', { angle: 30, color: '#FF3D7F',
    stops: [{ at: 0, color: '#FF3D7F' }, { at: 1, color: '#FFB020' }] }),
];
// Who owns what (entitlements) and what each account shows. Two of the made-up channel accounts
// (emoteChannels, k = 4 and 6) wear paints too, so an emote's channel list shows several.
const CHANNEL_ACC = (k) => `01JD8XACC${String(k).padStart(17, '0')}`;
export const C_OWNED = {
  [CHANNEL_ACC(4)]: { BADGE: [], PAINT: [PAINTS[0].id] },
  [CHANNEL_ACC(6)]: { BADGE: [], PAINT: [PAINTS[1].id] },
  [ME_ID]: { BADGE: [BADGES[0].id, BADGES[1].id, BADGES[2].id, BADGES[3].id], PAINT: [PAINTS[0].id, PAINTS[1].id, PAINTS[3].id] },
  [OTHERS[0].id]: { BADGE: [BADGES[1].id], PAINT: [PAINTS[2].id] },
  // The account the signed-in one edits with PROFILE: several to choose from (the cosmetic preview's editor case).
  [OTHERS[4].id]: { BADGE: [BADGES[0].id, BADGES[2].id], PAINT: [PAINTS[1].id, PAINTS[0].id, PAINTS[2].id] },
  // Badge only.
  [OTHERS[1].id]: { BADGE: [BADGES[0].id], PAINT: [] },
};
/** What is left of each account's changes to its look, and since when. */
const LOOK_CHANGES = {};
export const C_SELECTED = {
  [CHANNEL_ACC(4)]: { badgeId: null, paintId: PAINTS[0].id },
  [CHANNEL_ACC(6)]: { badgeId: null, paintId: PAINTS[1].id },
  [ME_ID]: { badgeId: BADGES[0].id, paintId: PAINTS[3].id, fontId: 'retro' },
  [OTHERS[0].id]: { badgeId: BADGES[1].id, paintId: PAINTS[2].id },
  [OTHERS[4].id]: { badgeId: null, paintId: PAINTS[1].id, fontId: 'script' },
  [OTHERS[1].id]: { badgeId: BADGES[0].id, paintId: null },
};
// MOCK_HELP=1: badges from the site, and no paint, badge or font worn by anyone.
if (HELP) {
  const real = JSON.parse(readFileSync(new URL('../e2e/fixtures/help-emotes.json', import.meta.url), 'utf8')).badges;
  real.forEach((r, i) => Object.assign(BADGES[i], { name: r.name, tooltip: r.tooltip, requiresSubscription: r.sub,
    image: { ...BADGES[i].image, id: `${BADGES[i].image.id.slice(0, -1)}${i}`, host: r.host, animated: r.animated,
      files: BADGES[i].image.files.filter((f) => r.files.includes(f.name)) } }));
  for (const id of Object.keys(C_SELECTED)) C_SELECTED[id] = { badgeId: null, paintId: null, fontId: null };
}
// Subscriptions (ADR 0047): account id -> when its periods run out. The two accounts showing the
// subscriber-only Aurora are subscribers; the signed-in account isn't until it redeems a code with days.
const IN_30_DAYS = new Date(Date.now() + 30 * 86400_000).toISOString();
export const SUBSCRIPTIONS = new Map([[CHANNEL_ACC(6), IN_30_DAYS], [OTHERS[4].id, IN_30_DAYS]]);
// The signed-in account is also a subscriber while the subscription mock (MOCK_SUBSCRIPTION, gifts) says so.
const heldByCode = (id) => SUBSCRIPTIONS.has(id) && Date.parse(SUBSCRIPTIONS.get(id)) > Date.now();
export const isSubscriber = (id) => heldByCode(id) || (id === ME_ID && subscribedNow());
/** When the subscription shown for an account runs out (the later of a redeemed code and the mock subscription). */
export const subscriptionEnd = (id) => {
  const ends = [heldByCode(id) ? SUBSCRIPTIONS.get(id) : null, id === ME_ID && subscribedNow() ? subscriptionEndsAt() : null].filter(Boolean);
  return ends.sort().pop() ?? null;
};
/** Adds days after a running subscription; returns when it now ends. */
export function addSubscription(id, days) {
  const from = heldByCode(id) ? Date.parse(SUBSCRIPTIONS.get(id)) : Date.now();
  const ends = new Date(from + days * 86400_000).toISOString();
  SUBSCRIPTIONS.set(id, ends);
  return ends;
}
// Held through a subscriber reward (ADR 0050) by the signed-in account, so it shows the locked
// picker while it isn't subscribed: the Helper badge (1 month step) and the Aurora paint (every subscriber step).
export const REWARD_HELD = { BADGE: ['01JD8XBDG000000000000000002'], PAINT: ['01JD8XPNT000000000000000002'] };
const rewardLocked = (kind, id, accountId) => accountId === ME_ID && REWARD_HELD[kind].includes(id);
// "All cosmetics" lifts every lock, subscriber-only included.
const locked = (kind, id, accountId) => !ALL_FLAG.has(accountId) && (rewardLocked(kind, id, accountId) || Boolean((kind === 'BADGE' ? BADGES : PAINTS).find((c) => c.id === id)?.requiresSubscription));
/** What an account shows: a subscriber-only pick shows as none without a subscription. */
export const shown = (accountId) => {
  const sel = C_SELECTED[accountId] ?? { badgeId: null, paintId: null };
  const sub = isSubscriber(accountId);
  return {
    badgeId: sel.badgeId && (sub || !locked('BADGE', sel.badgeId, accountId)) ? sel.badgeId : null,
    paintId: sel.paintId && (sub || !locked('PAINT', sel.paintId, accountId)) ? sel.paintId : null,
    fontId: canUseFonts(accountId) ? (sel.fontId ?? null) : null,
  };
};
// Name fonts (ADR 0094): the real files, from the API's assets.
export const FONTS = ['Bubble', 'Retro', 'Brush', 'Script', 'Pixel', 'Gothic', 'Metal', 'Elegant', 'Slab'].map((name) => {
  const id = name.toLowerCase();
  return { id, name, url: `${BASE}/cosmetics/fonts/${id}/font.woff2`, licenseUrl: `${BASE}/cosmetics/fonts/${id}/license.txt` };
});
const canUseFonts = (accountId) => ALL_FLAG.has(accountId) || isSubscriber(accountId);
export const C_GRANTS = Object.entries(C_OWNED).flatMap(([account, kinds]) => Object.entries(kinds).flatMap(([kind, list]) =>
  list.map((cosmeticId) => ({ accountId: account, kind, cosmeticId, source: 'GRANT', reason: 'Sample grant (mock data)', grantedBy: ME_SUMMARY, grantedAt: C_TIME }))));
// Chatters the batch lookup knows (platform user id -> account).
const C_CHATTERS = { '141981764': ME_ID, '55500001': OTHERS[0].id, '55500003': OTHERS[4].id };
let cosmeticSeq = 0;
// The next number for an id made here (badges, paints and uploaded pictures share it).
export const nextCosmeticSeq = () => cosmeticSeq++;
export const cosmeticCatalog = () => ({ badges: BADGES, paints: PAINTS, fonts: FONTS });
// What the public reads list (GraphQL cosmetics, GET /v1/cosmetics): only cosmetics held by an
// account or in a shop item on sale. Staff with a cosmetics.* permission (the mock's admin) get all.
export const releasedCatalog = (staff) => {
  if (staff) return cosmeticCatalog();
  const now = Date.now();
  const onSale = SHOP_ITEMS.filter((i) => i.visible !== false && !i.deleted && (!i.activeFrom || Date.parse(i.activeFrom) <= now) && (!i.activeTo || Date.parse(i.activeTo) > now));
  const held = (kind, id) => Object.values(C_OWNED).some((o) => o[kind].includes(id));
  const sold = (key, id) => onSale.some((i) => (i[key] ?? []).includes(id));
  return { badges: BADGES.filter((b) => held('BADGE', b.id) || sold('badgeIds', b.id)), paints: PAINTS.filter((p) => held('PAINT', p.id) || sold('paintIds', p.id)), fonts: FONTS };
};
// The accounts with "all cosmetics" on: account id -> { since, by }. One more source, worked out
// when ownership is asked (not rows in C_OWNED), so turning it off leaves the other sources.
export const ALL_FLAG = new Map();
/** Who owns a cosmetic: everyone given it, and every account with all cosmetics, each once. */
const countOut = (kind, id) => ({
  id,
  owners: new Set([...C_GRANTS.filter((g) => g.kind === kind && g.cosmeticId === id).map((g) => g.accountId), ...ALL_FLAG.keys()]).size,
  active: Object.values(C_SELECTED).filter((s) => s[kind === 'BADGE' ? 'badgeId' : 'paintId'] === id).length,
});
const allCosmetics = (id) => ({ accountId: id, enabled: ALL_FLAG.has(id), since: ALL_FLAG.get(id)?.since ?? null, by: ALL_FLAG.get(id)?.by ?? null });
export const ownedIds = (accountId) => {
  const rows = C_OWNED[accountId] ?? { BADGE: [], PAINT: [] };
  return ALL_FLAG.has(accountId) ? { BADGE: BADGES.map((b) => b.id), PAINT: PAINTS.map((p) => p.id) } : rows;
};
const ownedOut = (accountId) => {
  const owned = ownedIds(accountId);
  const sel = shown(accountId);
  return { account: publicAccount(accountId) ?? { id: accountId, displayName: '', avatar: null },
    badges: BADGES.filter((b) => owned.BADGE.includes(b.id)), paints: PAINTS.filter((p) => owned.PAINT.includes(p.id)),
    badgeId: sel.badgeId, paintId: sel.paintId, fontId: sel.fontId, canUseFonts: canUseFonts(accountId),
    // Locked: subscriber-only ones and reward ones, while there is no running subscription.
    lockedBadgeIds: isSubscriber(accountId) ? [] : owned.BADGE.filter((id) => locked('BADGE', id, accountId)),
    lockedPaintIds: isSubscriber(accountId) ? [] : owned.PAINT.filter((id) => locked('PAINT', id, accountId)),
    rewardBadgeIds: owned.BADGE.filter((id) => rewardLocked('BADGE', id, accountId)),
    rewardPaintIds: owned.PAINT.filter((id) => rewardLocked('PAINT', id, accountId)),
    subscribed: isSubscriber(accountId), subscriptionEndsAt: isSubscriber(accountId) ? subscriptionEnd(accountId) : null };
};
export const userCosmeticsOut = (platform, ids = []) => {
  if (ids.length > 100) return null;
  const chatter = (id) => linkedChatter(platform, id) ?? (platform === 'TWITCH' ? C_CHATTERS[id] : undefined);
  return [...new Set(ids)].filter((id) => chatter(id)).sort().map((id) => {
    const sel = shown(chatter(id));
    return { platformUserId: id, badgeId: sel.badgeId ?? null, paintId: sel.paintId ?? null, fontId: sel.fontId };
  }).filter((u) => u.badgeId || u.paintId || u.fontId);
};
const entitlementOut = (g) => ({ account: publicAccount(g.accountId) ?? ME_SUMMARY, kind: g.kind, cosmeticId: g.cosmeticId,
  source: g.source, reason: g.reason, grantedBy: g.grantedBy, grantedAt: g.grantedAt });
const dropSelections = (kind, id) => {
  for (const sel of Object.values(C_SELECTED)) if (sel[kind === 'BADGE' ? 'badgeId' : 'paintId'] === id) sel[kind === 'BADGE' ? 'badgeId' : 'paintId'] = null;
};
const hexColor = (c) => typeof c === 'string' && /^#([0-9a-fA-F]{6}|[0-9a-fA-F]{8})$/.test(c);
function checkPaint(input) {
  if (!input || typeof input.name !== 'string' || !input.name.trim() || input.name.trim().length > 32) return ['Names are 1 to 32 characters.', 'bad_name'];
  if (input.angle != null && (input.angle < 0 || input.angle > 360)) return ['The angle is 0 to 360 degrees.', 'bad_angle'];
  if (input.color && !hexColor(input.color)) return ['Use #RRGGBB or #RRGGBBAA.', 'bad_color'];
  const stops = input.stops ?? [];
  if (input.kind === 'IMAGE') {
    if (stops.length) return ['IMAGE paints take no stops.', 'bad_stops'];
    if (!input.imageId) return ['IMAGE paints need an imageId.', 'bad_image'];
  } else {
    if (input.imageId) return ['Only IMAGE paints take an image.', 'bad_image'];
    if (stops.length < 2 || stops.length > 10) return ['Gradients take 2 to 10 stops.', 'bad_stops'];
    let last = 0;
    for (const st of stops) {
      if (!(st.at >= 0 && st.at <= 1) || st.at < last) return ['Stops go from 0 to 1, each at or after the one before.', 'bad_stops'];
      if (!hexColor(st.color)) return ['Use #RRGGBB or #RRGGBBAA.', 'bad_color'];
      last = st.at;
    }
  }
  const shadows = input.shadows ?? [];
  if (shadows.length > 4) return ['At most 4 shadows.', 'bad_shadows'];
  for (const sh of shadows) {
    if (Math.abs(sh.x) > 16 || Math.abs(sh.y) > 16 || sh.radius < 0 || sh.radius > 16) return ['Shadow offsets are -16 to 16 px, the radius 0 to 16 px.', 'bad_shadows'];
    if (!hexColor(sh.color)) return ['Use #RRGGBB or #RRGGBBAA.', 'bad_color'];
  }
  return null;
}
const upper = (c) => (c ? c.toUpperCase() : c);
const paintFrom = (id, input, before) => ({
  ...(before ?? { createdAt: new Date().toISOString() }), id, name: input.name.trim(), kind: input.kind,
  angle: input.angle ?? 90, repeat: input.repeat ?? false, shape: input.shape ?? 'CIRCLE', color: upper(input.color) || null,
  stops: (input.stops ?? []).map((st) => ({ at: st.at, color: upper(st.color) })),
  shadows: (input.shadows ?? []).map((sh) => ({ ...sh, color: upper(sh.color) })),
  image: input.imageId ? C_IMAGES.find((i) => i.id === input.imageId) ?? null : null, updatedAt: new Date().toISOString(),
  requiresSubscription: input.requiresSubscription ?? before?.requiresSubscription ?? false,
});

// The signed-in admin's paint generator history (kept while the mock runs).
const STUDIO_HISTORY = { text: '[]' };

// What the website calls a badge, by badge ID (ADR 0109).
const SITE_NAMES = new Map();

// The cosmetics root fields. Returns null when the operation has none.
export function cosmeticsAnswer(q, v, session, admin) {
  const has = (field) => new RegExp(`\\b${field}\\s*[({]`).test(q) || new RegExp(`\\b${field}\\s*$`, 'm').test(q);
  const mutation = /^\s*mutation/.test(q);
  const staff = (perm) => (!session ? err('Sign in to use this.', 'signed_out') : admin ? null : err(`Requires ${perm}.`, 'forbidden'));
  if (!mutation) {
    const fields = ['cosmetics', 'badgeSiteNames', 'cosmeticCounts', 'userCosmetics', 'myCosmetics', 'cosmeticCollection', 'cosmeticImage', 'cosmeticEntitlements', 'accountAllCosmetics', 'paintStudioHistory'].filter(has);
    if (!fields.length) return null;
    const data = {};
    for (const f of fields) {
      if (f === 'cosmetics') data.cosmetics = releasedCatalog(admin);
      if (f === 'badgeSiteNames') data.badgeSiteNames = [...SITE_NAMES].map(([badgeId, siteName]) => ({ badgeId, siteName }));
      if (f === 'cosmeticCounts') data.cosmeticCounts = { badges: BADGES.map((b) => countOut('BADGE', b.id)), paints: PAINTS.map((p) => countOut('PAINT', p.id)) };
      if (f === 'userCosmetics') {
        const out = userCosmeticsOut(v.platform ?? 'TWITCH', v.userIds ?? []);
        if (!out) return err('Look up at most 100 users at once.', 'too_many');
        data.userCosmetics = out;
      }
      if (f === 'myCosmetics') {
        if (!session) return err('Sign in to use this.', 'signed_out');
        const who = v.accountId || ME_ID;
        if (who !== ME_ID && !admin && !flagsOn(who).includes('PROFILE')) return err('Only the account owner, editors with the profile permission and staff with cosmetics.grant can do this.', 'forbidden');
        data.myCosmetics = ownedOut(who);
      }
      if (f === 'cosmeticCollection') {
        // Public: every badge and paint the account owns.
        const o = publicAccount(v.accountId) ? ownedOut(v.accountId) : { badges: [], paints: [] };
        data.cosmeticCollection = { accountId: v.accountId, badges: o.badges, paints: o.paints };
      }
      if (f === 'paintStudioHistory') {
        const denied = staff('cosmetics.manage');
        if (denied) return denied;
        data.paintStudioHistory = STUDIO_HISTORY.text;
      }
      if (f === 'cosmeticImage') {
        const denied = staff('cosmetics.manage');
        if (denied) return denied;
        data.cosmeticImage = C_IMAGES.find((i) => i.id === v.id) ?? null;
      }
      if (f === 'accountAllCosmetics') {
        const denied = staff('cosmetics.grant');
        if (denied) return denied;
        if (!publicAccount(v.accountId)) return err('Not found.', 'not_found');
        data.accountAllCosmetics = allCosmetics(v.accountId);
      }
      if (f === 'cosmeticEntitlements') {
        const denied = staff('cosmetics.grant');
        if (denied) return denied;
        const rows = C_GRANTS.filter((g) => g.kind === (v.kind ?? 'BADGE') && (!v.accountId || g.accountId === v.accountId) && (!v.cosmeticId || g.cosmeticId === v.cosmeticId));
        const per = Math.min(100, Math.max(1, v.perPage ?? 50));
        const page = Math.max(1, v.page ?? 1);
        data.cosmeticEntitlements = { total: rows.length, items: rows.slice((page - 1) * per, page * per).map(entitlementOut) };
      }
    }
    return { data };
  }
  if (has('selectCosmetics')) {
    if (!session) return err('Sign in to use this.', 'signed_out');
    const who = v.ownerId || ME_ID;
    if (who !== ME_ID && !admin && !flagsOn(who).includes('PROFILE')) return err('Only the account owner, editors with the profile permission and staff with cosmetics.grant can do this.', 'forbidden');
    const owned = ownedIds(who);
    const sel = (C_SELECTED[who] ??= { badgeId: null, paintId: null });
    const next = { ...sel };
    // As the API: a field is changed when the operation names it; a declared variable that
    // isn't sent reads as null (so an operation naming both clears the one left out).
    const named = (f) => new RegExp(`\\b${f}\\s*:`).test(q);
    if (named('badgeId')) next.badgeId = v.badgeId || null;
    if (named('paintId')) next.paintId = v.paintId || null;
    if ((next.badgeId && !owned.BADGE.includes(next.badgeId)) || (next.paintId && !owned.PAINT.includes(next.paintId)))
      return err('You can only show cosmetics the account owns.', 'not_owned');
    // A subscriber-only pick needs a subscription (ADR 0047); a field left out is never refused.
    if (!isSubscriber(who) && ((v.badgeId && locked('BADGE', v.badgeId, who)) || (v.paintId && locked('PAINT', v.paintId, who))))
      return err('Only subscribers can show that. You keep it, and can show it once you subscribe.', 'subscription_required');
    if (named('fontId')) {
      if (v.fontId && !FONTS.some((f) => f.id === v.fontId)) return err('Not found.', 'not_found');
      if (v.fontId && !canUseFonts(who)) return err('Only subscribers can show that. You keep it, and can show it once you subscribe.', 'subscription_required');
      next.fontId = v.fontId || null;
    }
    // As the API (ADR 0111): 30 changes at once, then one every 2 seconds.
    if (['badgeId', 'paintId', 'fontId'].some((f) => (next[f] ?? null) !== (sel[f] ?? null))) {
      const now = Date.now();
      const was = LOOK_CHANGES[who] ?? { left: 30, at: now };
      const left = Math.min(30, was.left + (now - was.at) / 2000);
      LOOK_CHANGES[who] = { left: left < 1 ? left : left - 1, at: now };
      if (left < 1) return err('Too many changes at once. Try again in a moment.', 'rate_limited');
    }
    Object.assign(sel, next);
    return { data: { selectCosmetics: ownedOut(who) } };
  }
  if (has('setCosmeticRequiresSubscription')) {
    const denied = staff('cosmetics.manage');
    if (denied) return denied;
    const c = (v.kind === 'PAINT' ? PAINTS : BADGES).find((x) => x.id === v.id);
    if (!c) return err('Not found.', 'not_found');
    const changed = c.requiresSubscription !== Boolean(v.required);
    c.requiresSubscription = Boolean(v.required);
    return { data: { setCosmeticRequiresSubscription: changed } };
  }
  if (has('savePaintStudioHistory')) {
    const denied = staff('cosmetics.manage');
    if (denied) return denied;
    // As the API checks it: a JSON list of up to 200 objects in 256 KB.
    let list = null;
    try {
      list = JSON.parse(String(v.history ?? ''));
    } catch {}
    if (String(v.history ?? '').length > 256 * 1024 || !Array.isArray(list) || list.length > 200 || !list.every((e) => e && typeof e === 'object' && !Array.isArray(e)))
      return err('The generator history must be a list of up to 200 paints in 256 KB.', 'bad_studio_history');
    STUDIO_HISTORY.text = JSON.stringify(list);
    return { data: { savePaintStudioHistory: true } };
  }
  if (has('remakeCosmeticImage')) {
    const denied = staff('cosmetics.manage');
    if (denied) return denied;
    const img = C_IMAGES.find((i) => i.id === v.id);
    if (!img) return err('Not found.', 'not_found');
    // The job runs again: a badge gets every size of the ladder a moment later.
    if (img.kind === 'BADGE')
      setTimeout(() => Object.assign(img, { files: ladderFiles(img.animated, img.files[0]?.size ?? 300, BADGE_LADDER, [Math.min(img.width, 512), Math.min(img.height, 512)]) }), Number(process.env.MOCK_IMAGE_DELAY ?? 2000));
    // A paint gets the 512 px tall file (4:1 pictures here, as the originals the mock keeps).
    if (img.kind === 'PAINT' && !img.files.some((f) => f.name === '512.webp'))
      setTimeout(() => Object.assign(img, { files: paintFiles(img.animated, img.files[0]?.size ?? 3000) }), Number(process.env.MOCK_IMAGE_DELAY ?? 2000));
    return { data: { remakeCosmeticImage: img } };
  }
  for (const [field, perm] of [['createBadge', 'manage'], ['updateBadge', 'manage'], ['setBadgeSiteName', 'manage'], ['deleteBadge', 'delete'], ['createPaint', 'manage'],
    ['updatePaint', 'manage'], ['deletePaint', 'delete'], ['grantCosmetic', 'grant'], ['revokeCosmetic', 'grant'], ['setAllCosmetics', 'grant_all']]) {
    if (!has(field)) continue;
    const denied = staff(`cosmetics.${perm}`);
    if (denied) return denied;
    const input = v.input ?? {};
    switch (field) {
      case 'createBadge':
      case 'updateBadge': {
        const before = field === 'updateBadge' ? BADGES.find((b) => b.id === v.id) : null;
        if (field === 'updateBadge' && !before) return err('Not found.', 'not_found');
        const name = input.name ?? before?.name;
        if (typeof name !== 'string' || !name.trim() || name.trim().length > 32) return err('Names are 1 to 32 characters.', 'bad_name');
        if (BADGES.some((b) => b !== before && b.name.toLowerCase() === name.trim().toLowerCase())) return err('A badge with that name exists already.', 'name_taken');
        // Optional: left out keeps the old one (a new badge: none); empty is the badge's name.
        const given = input.tooltip ?? before?.tooltip ?? '';
        const tooltip = typeof given === 'string' && given.trim() ? given : String(input.name ?? before?.name ?? '');
        if (tooltip.trim().length > 64) return err('Tooltips must be 1 to 64 characters.', 'bad_tooltip');
        const image = input.imageId ? C_IMAGES.find((i) => i.id === input.imageId && i.kind === 'BADGE') : before?.image;
        if (!image) return err('No badge picture with that ID.', 'bad_image');
        if (!image.ready) return err('That picture\u2019s files are still being made. Try again in a moment.', 'image_not_ready');
        const now = new Date().toISOString();
        const badge = { ...(before ?? { id: `01JD8XBDG${String(100 + nextCosmeticSeq()).padStart(17, '0')}`, createdAt: now }), name: name.trim(), tooltip: tooltip.trim(), image, updatedAt: now,
          requiresSubscription: input.requiresSubscription ?? before?.requiresSubscription ?? false };
        if (before) BADGES[BADGES.indexOf(before)] = badge;
        else BADGES.push(badge);
        return { data: { [field]: badge } };
      }
      case 'setBadgeSiteName': {
        if (!BADGES.some((b) => b.id === v.badgeId)) return err('Not found.', 'not_found');
        const siteName = (v.siteName ?? '').trim();
        if (siteName.length > 32) return err('Names must be 1 to 32 characters.', 'bad_name');
        if (siteName) SITE_NAMES.set(v.badgeId, siteName);
        else SITE_NAMES.delete(v.badgeId);
        return { data: { setBadgeSiteName: siteName ? { badgeId: v.badgeId, siteName } : null } };
      }
      case 'deleteBadge': {
        const i = BADGES.findIndex((b) => b.id === v.id);
        if (i >= 0) {
          BADGES.splice(i, 1);
          for (const o of Object.values(C_OWNED)) o.BADGE = o.BADGE.filter((id) => id !== v.id);
          dropSelections('BADGE', v.id);
        }
        return { data: { deleteBadge: i >= 0 } };
      }
      case 'createPaint':
      case 'updatePaint': {
        const before = field === 'updatePaint' ? PAINTS.find((x) => x.id === v.id) : null;
        if (field === 'updatePaint' && !before) return err('Not found.', 'not_found');
        const bad = checkPaint(input);
        if (bad) return err(...bad);
        if (PAINTS.some((x) => x !== before && x.name.toLowerCase() === input.name.trim().toLowerCase())) return err('A paint with that name exists already.', 'name_taken');
        if (input.imageId && !C_IMAGES.some((i) => i.id === input.imageId && i.kind === 'PAINT')) return err('No paint picture with that ID.', 'bad_image');
        const paint = paintFrom(before?.id ?? `01JD8XPNT${String(100 + nextCosmeticSeq()).padStart(17, '0')}`, input, before);
        if (before) PAINTS[PAINTS.indexOf(before)] = paint;
        else PAINTS.push(paint);
        return { data: { [field]: paint } };
      }
      case 'deletePaint': {
        const i = PAINTS.findIndex((x) => x.id === v.id);
        if (i >= 0) {
          PAINTS.splice(i, 1);
          for (const o of Object.values(C_OWNED)) o.PAINT = o.PAINT.filter((id) => id !== v.id);
          dropSelections('PAINT', v.id);
        }
        return { data: { deletePaint: i >= 0 } };
      }
      case 'grantCosmetic': {
        const { accountId, kind, cosmeticId, reason } = input;
        if (!publicAccount(accountId) || !(kind === 'BADGE' ? BADGES : PAINTS).some((c) => c.id === cosmeticId)) return err('Not found.', 'not_found');
        const why = typeof reason === 'string' ? reason.trim() : '';
        if (why.length > 500) return err('Enter a reason between 1 and 500 characters.', 'bad_reason');
        const owned = (C_OWNED[accountId] ??= { BADGE: [], PAINT: [] });
        if (owned[kind].includes(cosmeticId)) return err('They own that already.', 'already_owned');
        owned[kind].push(cosmeticId);
        const g = { accountId, kind, cosmeticId, source: 'GRANT', reason: why || null, grantedBy: ME_SUMMARY, grantedAt: new Date().toISOString() };
        C_GRANTS.unshift(g);
        return { data: { grantCosmetic: entitlementOut(g) } };
      }
      case 'setAllCosmetics': {
        if (!publicAccount(v.accountId)) return err('Not found.', 'not_found');
        const on = ALL_FLAG.has(v.accountId);
        if (v.enabled && !on) ALL_FLAG.set(v.accountId, { since: new Date().toISOString(), by: ME_ID });
        if (!v.enabled && on) {
          ALL_FLAG.delete(v.accountId);
          // What it only had through the flag is unequipped.
          const rows = C_OWNED[v.accountId] ?? { BADGE: [], PAINT: [] };
          const sel = C_SELECTED[v.accountId];
          if (sel) {
            if (sel.badgeId && !rows.BADGE.includes(sel.badgeId)) sel.badgeId = null;
            if (sel.paintId && !rows.PAINT.includes(sel.paintId)) sel.paintId = null;
          }
        }
        return { data: { setAllCosmetics: allCosmetics(v.accountId) } };
      }
      case 'revokeCosmetic': {
        const owned = C_OWNED[v.accountId];
        const had = Boolean(owned?.[v.kind]?.includes(v.cosmeticId));
        // An event holder's list of the event's cosmetics (dev/mock/admin-events.mjs) follows.
        const fromEvent = dropEventCosmetic(v.accountId, v.kind, v.cosmeticId);
        if (had) {
          owned[v.kind] = owned[v.kind].filter((id) => id !== v.cosmeticId);
          const i = C_GRANTS.findIndex((g) => g.accountId === v.accountId && g.kind === v.kind && g.cosmeticId === v.cosmeticId);
          if (i >= 0) C_GRANTS.splice(i, 1);
          const sel = C_SELECTED[v.accountId];
          const key = v.kind === 'BADGE' ? 'badgeId' : 'paintId';
          if (sel?.[key] === v.cosmeticId && !ALL_FLAG.has(v.accountId)) sel[key] = null;
        }
        return { data: { revokeCosmetic: had || fromEvent } };
      }
    }
  }
  return null;
}
