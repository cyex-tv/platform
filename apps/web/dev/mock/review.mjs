// Mock API: review. See ../mock-api.mjs.
import { ME_ID, OTHERS } from './config.mjs';
import { ALL, MINE, NOW, emote } from './emotes.mjs';
import { findEmote } from './sets.mjs';
import { badCursor, pageOf } from './cursor.mjs';
import { STANDING } from './standing.mjs';

// Names in other scripts the sample uploads take now and then (ADR 0046).
const NAMES_ELSEWHERE = ['кекВ', 'ضحك', 'смех', 'わらい', 'γέλιο', 'ржака', 'قطة', '웃음', 'ขำ', 'हँसी'];
// The review queue: MOCK_PENDING uploads (default 60; try 3000 for a busy day), every 5th unlisted
// and every 7th private, each a few minutes after the last, all mixed across uploaders.
export const PENDING = Array.from({ length: Number(process.env.MOCK_PENDING ?? 60) }, (_, i) => {
  const e = emote(800 + i, OTHERS[i % OTHERS.length], 'PENDING');
  e.createdAt = new Date(NOW - (i + 1) * 7 * 60_000).toISOString();
  // Every upload is unlisted until its listing is approved (ADR 0039); the owner only makes it private.
  if (i % 7 === 3) Object.assign(e, { visibility: 'PRIVATE', flags: { ...e.flags, private: true } });
  else e.visibility = 'UNLISTED';
  // Every 6th is a re-upload of an approved sample (the same picture, a near name), so the detail
  // dialog's "Possible duplicates" has something to show.
  if (i % 6 === 0) {
    const twin = ALL[(i * 7) % ALL.length];
    Object.assign(e, { name: `${twin.name}2`, host: twin.host, files: twin.files, animated: twin.animated });
  }
  // Some names in other scripts, so the queue's script chips (ADR 0046) have something to show.
  if (i % 6 !== 0) {
    const other = NAMES_ELSEWHERE[Math.floor(i / 5) % NAMES_ELSEWHERE.length];
    if (i % 5 === 2 && other) e.name = `${other}${i}`;
  }
  // Every 9th is wider than 3:1 (4:1): personal use is denied at upload (ADR 0043) and can't be approved.
  if (i % 9 === 4) {
    e.files = [1, 2, 3, 4].map((k) => ({ name: `${k}x.webp`, format: 'WEBP', scale: k, width: 128 * k, height: 32 * k, size: 900 * k, isStatic: false }));
    e.flags = { ...e.flags, wide: true };
    e.approvals = { publicListing: 'PENDING', personalUse: 'DENIED', listingRequested: true };
  }
  return e;
});
// Reviewed this session (the Resolved tab), the latest first, with when.
export const RESOLVED = [];

// ---- Review hints (ADR 0046): where an upload came from and the script of its name ---------------
// Staff only: kept apart from the emote, so only the review queue's items carry them (as the API
// fills them in for reviewQueue alone). Cloudflare's country per upload; some uploads have none.
const COUNTRY_CYCLE = ['DE', 'US', 'RU', 'BR', null, 'SA', 'GB', 'UA', 'JP', 'PL', 'KZ', null, 'FR', 'EG', 'IN', 'MX', 'KR', 'TR', 'AU', 'NG', 'BY', 'PH'];
export const UPLOAD_COUNTRY = new Map(PENDING.map((e, i) => [e.id, COUNTRY_CYCLE[i % COUNTRY_CYCLE.length]]));
// The API's region table (crates/shared/src/review_hints.rs), for the countries the mock uses and a few more.
const REGION_OF = {
  EUROPE: ['AT', 'BE', 'CH', 'CZ', 'DE', 'DK', 'ES', 'FI', 'FR', 'GB', 'IE', 'IT', 'NL', 'NO', 'PL', 'PT', 'RO', 'SE'],
  CIS: ['AM', 'AZ', 'BY', 'GE', 'KG', 'KZ', 'MD', 'RU', 'TJ', 'TM', 'UA', 'UZ'],
  MIDDLE_EAST_NORTH_AFRICA: ['AE', 'DZ', 'EG', 'IL', 'IQ', 'IR', 'JO', 'MA', 'SA', 'TN', 'TR'],
  SUB_SAHARAN_AFRICA: ['ET', 'GH', 'KE', 'NG', 'ZA'],
  NORTH_AMERICA: ['CA', 'US'],
  LATIN_AMERICA: ['AR', 'BR', 'CL', 'CO', 'MX', 'PE'],
  SOUTH_ASIA: ['BD', 'IN', 'LK', 'PK'],
  EAST_ASIA: ['CN', 'HK', 'JP', 'KR', 'TW'],
  SOUTHEAST_ASIA: ['ID', 'MY', 'PH', 'SG', 'TH', 'VN'],
  OCEANIA: ['AU', 'NZ'],
};
export const regionOf = (country) => (country ? Object.keys(REGION_OF).find((r) => REGION_OF[r].includes(country)) ?? 'OTHER' : 'UNKNOWN');
// The main script of the name and tags, as the API works it out: the non-Latin script with the most
// letters, else LATIN. Kana makes Han Japanese, hangul Korean.
const SCRIPTS = [
  ['CYRILLIC', /\p{Script=Cyrillic}/u], ['ARABIC', /\p{Script=Arabic}/u], ['HEBREW', /\p{Script=Hebrew}/u],
  ['GREEK', /\p{Script=Greek}/u], ['HAN', /\p{Script=Han}/u], ['KANA', /[\p{Script=Hiragana}\p{Script=Katakana}]/u],
  ['HANGUL', /\p{Script=Hangul}/u], ['THAI', /\p{Script=Thai}/u], ['DEVANAGARI', /\p{Script=Devanagari}/u],
];
export function scriptOf(name, tags = []) {
  const n = {};
  let other = 0;
  for (const c of [name, ...tags].join('')) {
    if (!/\p{L}/u.test(c) || /\p{Script=Latin}/u.test(c)) continue;
    const hit = SCRIPTS.find(([, re]) => re.test(c));
    if (hit) n[hit[0]] = (n[hit[0]] ?? 0) + 1;
    else other++;
  }
  const han = n.HAN ?? 0;
  const counts = [
    ['CYRILLIC', n.CYRILLIC ?? 0], ['ARABIC', n.ARABIC ?? 0], ['HEBREW', n.HEBREW ?? 0], ['GREEK', n.GREEK ?? 0],
    ['CHINESE', n.KANA || n.HANGUL ? 0 : han], ['JAPANESE', (n.KANA ?? 0) + (n.KANA ? han : 0)],
    ['KOREAN', (n.HANGUL ?? 0) + (!n.KANA && n.HANGUL ? han : 0)], ['THAI', n.THAI ?? 0], ['DEVANAGARI', n.DEVANAGARI ?? 0], ['OTHER', other],
  ];
  let best = ['LATIN', 0];
  for (const c of counts) if (c[1] > best[1]) best = c;
  return best[0];
}
/** An emote with its review hints, for the review queue's answer only. */
export const withHints = (e) => {
  const uploadCountry = UPLOAD_COUNTRY.get(e.id) ?? null;
  return { ...e, uploadCountry, uploadRegion: regionOf(uploadCountry), nameScript: scriptOf(e.name, e.tags ?? []), frameCount: e.animated ? 24 : 1 };
};
/** Whether an emote passes a queue filter's country, region and script (ADR 0046), leaving out `skip`. */
function hintsMatch(e, f, skip) {
  const country = UPLOAD_COUNTRY.get(e.id) ?? null;
  if (skip !== 'place') {
    if (f.country && country !== String(f.country).trim().toUpperCase()) return false;
    if (f.region && regionOf(country) !== f.region) return false;
  }
  if (skip !== 'script' && f.script && scriptOf(e.name, e.tags ?? []) !== f.script) return false;
  return true;
}
export const EMOTE_NOTES = { [PENDING[0]?.id]: [{ id: 'ENOTE1', authorId: OTHERS[0].id, body: 'Same uploader sent a near copy last week; compare before approving.', createdAt: new Date(NOW - 3600_000).toISOString() }] };
export const EMOTE_LOG = {};
export const logEmote = (id, action, after = null) => (EMOTE_LOG[id] ??= []).unshift({ id: 'ELOG' + Math.random().toString(36).slice(2, 10), actorId: ME_ID, action, before: null, after: after && JSON.stringify(after), createdAt: new Date().toISOString() });
// Emotes by the SHA-256 of their file: what the mock's uploads were made from. MOCK_SAME_FILE=<sha>
// makes that file "the same" as one public sample emote, to see the uploader's warning at once.
export const FILE_EMOTES = {};
if (process.env.MOCK_SAME_FILE) FILE_EMOTES[process.env.MOCK_SAME_FILE.toLowerCase()] = [ALL[3]];
// The review queue's ready reject reasons (the API seeds the same seven).
// The API's words for the two refusals (apps/api/src/upload.rs).
export const NSFW_REFUSAL = 'NSFW emotes aren’t allowed on cyex.tv, so there is no NSFW flag. Emotes that break the guidelines are removed.';
export const UNLISTED_REFUSAL = 'You can’t choose listed or unlisted: every emote is unlisted until a moderator approves its public listing. You can make it private.';
export let REVIEW_REASONS = ['Low quality or blurry', 'Already uploaded (a duplicate)', 'Not an emote', 'NSFW or sexual content (not allowed)', 'Hateful or harassing', 'The name breaks the rules', 'Flashing or strobing (photosensitivity risk)'];
export const setReviewReasons = (v) => { REVIEW_REASONS = v; };
// Trigram similarity, as pg_trgm's similarity(): lower-cased words padded with two spaces in front, one behind.
function trigrams(s) {
  const out = new Set();
  for (const w of s.toLowerCase().split(/[^\p{L}\p{N}]+/u).filter(Boolean)) {
    const p = `  ${w} `;
    for (let i = 0; i + 3 <= p.length; i++) out.add(p.slice(i, i + 3));
  }
  return out;
}
function similarity(a, b) {
  const x = trigrams(a), y = trigrams(b);
  if (!x.size || !y.size) return 0;
  let both = 0;
  for (const t of x) if (y.has(t)) both++;
  return both / (x.size + y.size - both);
}
// Pictures the mock calls close (90% or more), as `<emote under review>:<other emote>` -> percent. The first
// pending sample looks like the first approved one, so the review queue's strip shows a picture match.
export const PICTURE_MATCHES = new Map();
PENDING.forEach((e, i) => {
  if (i % 6 === 2) PICTURE_MATCHES.set(`${e.id}:${ALL[(i * 3 + 1) % ALL.length].id}`, 93);
});
// Possible duplicates of an emote, as emoteDuplicates answers: the same file first (in the mock, the
// same uploaded bytes, or a pending sample drawn with an approved emote's picture), then names at
// least half alike.
export function duplicatesOf(id) {
  const me = PENDING.find((e) => e.id === id) ?? RESOLVED.find((e) => e.id === id) ?? findEmote(id);
  if (!me) return null;
  const sameFile = new Set(Object.values(FILE_EMOTES).find((list) => list.some((e) => e.id === id)) ?? []);
  const seen = new Set();
  return [...ALL, ...PENDING, ...RESOLVED, ...MINE]
    .filter((e) => e.id !== id)
    .map((e) => {
      const same = sameFile.has(e) || Boolean(e.host && e.host === me.host && e.state === 'APPROVED');
      return { emote: e, sameFile: same,
        similarity: e.name.toLowerCase() === me.name.toLowerCase() ? 1 : Math.round(similarity(e.name, me.name) * 100) / 100,
        // Pictures 90% alike or more (the API's dHash check): the same file is 100; a few samples are
        // close; never the uploader's own emotes. The mock has no hashes, so the samples are fixed.
        picture: e.owner?.id === me.owner?.id ? null : same ? 100 : PICTURE_MATCHES.get(`${id}:${e.id}`) ?? null };
    })
    .filter((d) => (d.sameFile || d.similarity >= 0.5 || d.picture) && !seen.has(d.emote.id) && seen.add(d.emote.id))
    .sort((a, b) => Number(b.sameFile) - Number(a.sameFile) || (b.picture ?? 0) - (a.picture ?? 0) || b.similarity - a.similarity)
    .slice(0, 12);
}
/** Approved emotes whose personal use waits for a reviewer (the personal queue, ADR 0039), upload order. */
export const personalPending = () =>
  [...new Map([...MINE, ...ALL, ...RESOLVED, ...PENDING].map((e) => [e.id, e])).values()]
    .filter((e) => e.state === 'APPROVED' && e.approvals?.personalUse === 'PENDING')
    .sort((a, b) => a.createdAt.localeCompare(b.createdAt));
export const batchIds = (ids) => [...new Set((ids ?? []).map((x) => String(x).trim()))];
// When an undone approval sent an upload to the end of the queue (requeueEmotes, ADR 0024): the
// upload-time order reads this before createdAt, as the API reads requeued_at.
export const REQUEUED = new Map();
// When each emote was last reviewed, kept apart from the emote so no answer carries it.
export const REVIEWED_AT = new Map();
// Uploaders who are subscribers (ADR 0042): one sample uploader. Their uploads come first.
export const SUBSCRIBERS = new Set([OTHERS[1].id]);
const isSub = (e) => SUBSCRIBERS.has(e.owner?.id);
// Uploader karma (ADR 0041): the mock account's sample standing, and what staff reset.
const DAY = 86_400_000;
const stepFor = (streak) => (streak <= 10 ? 1 : streak <= 20 ? 2 : 3);
// Its history (amendment 1), replayed from a script so the standing and the history agree: a
// first streak, a denied listing (-3 since amendment 2), a second streak, a month without uploads
// (decay, stored when the takedown folded it in), a takedown, then a long streak up to 9 days ago.
// `decayFrom` is the last upload (amendment 2: the decay clock runs from it).
export const KARMA_EVENTS = new Map();
let MY_KARMA;
{
  const script = [
    ...Array.from({ length: 12 }, (_, i) => [170 - i * 2.5, 'APPROVED']),
    [138, 'DENIED'],
    ...Array.from({ length: 8 }, (_, i) => [136 - i * 2, 'APPROVED']),
    [92, 'DECAY'],
    [90, 'IMPORTED'],
    [80, 'REMOVED'],
    ...Array.from({ length: 30 }, (_, i) => [70 - i * 2.1, 'APPROVED']),
  ];
  let points = 0;
  let fromImports = 0;
  let streak = 0;
  let last = null;
  const out = [];
  script.forEach(([ago, kind], i) => {
    const at = new Date(NOW - ago * DAY).toISOString();
    const before = points;
    if (kind === 'APPROVED') {
      streak += 1;
      points += stepFor(streak);
      last = at;
    } else if (kind === 'IMPORTED') {
      points += 1;
      fromImports += 1;
    }
    else if (kind === 'DECAY') points = Math.max(0, points - 10);
    else {
      points = Math.max(-50, points - (kind === 'REMOVED' ? 10 : 3));
      streak = 0;
    }
    const e = kind === 'DECAY' ? null : MINE[i % MINE.length];
    out.push({ at, kind, delta: points - before, pointsAfter: points, streakAfter: streak, emoteId: e?.id ?? null, emoteName: e?.name ?? null, derived: false });
  });
  KARMA_EVENTS.set(ME_ID, out.reverse());
  MY_KARMA = { points, fromImports, streak, lastApprovedAt: last, decayFrom: new Date(NOW - 4 * DAY).toISOString() };
}
// Others' standings, public since amendment 2: OTHERS[1] above the threshold (no ceiling), and
// OTHERS[0] (an account the mock account uploads for) with the staff flag, so its rating is paused.
const ago = (d) => new Date(NOW - d * DAY).toISOString();
export const KARMA = new Map([
  [ME_ID, MY_KARMA],
  [OTHERS[1].id, { points: 124, streak: 36, lastApprovedAt: ago(3), decayFrom: ago(2) }],
  [OTHERS[0].id, { points: 42, streak: 5, lastApprovedAt: ago(40), decayFrom: ago(25) }],
]);
KARMA_EVENTS.set(OTHERS[1].id, [
  { at: ago(3), kind: 'APPROVED', delta: 3, pointsAfter: 124, streakAfter: 36, emoteId: null, emoteName: 'peepoWave', derived: false },
  { at: ago(9), kind: 'DENIED', delta: -3, pointsAfter: 121, streakAfter: 0, emoteId: null, emoteName: 'blurryCat', derived: false },
]);
// The staff "Instant approval" flag (amendment 2): account id -> { since, by }. MOCK_INSTANT=1 gives
// it to the mock account too.
export const INSTANT_FLAG = new Map([[OTHERS[0].id, { since: ago(20), by: OTHERS[3].id }]]);
if (process.env.MOCK_INSTANT === '1') INSTANT_FLAG.set(ME_ID, { since: ago(1), by: OTHERS[3].id });
const pausedAt = (id) => {
  const f = INSTANT_FLAG.get(id);
  return f ? Math.min(Date.now(), Date.parse(f.since)) : null;
};
const blank = () => ({ points: 0, streak: 0, lastApprovedAt: null, decayFrom: null });
/** An account's history as `myKarmaHistory` / `accountKarmaHistory` answer it: the stored changes, the decay not stored yet on top, and the series. */
export function karmaHistoryOf(id, first = 50) {
  const k = KARMA.get(id) ?? blank();
  const stored = KARMA_EVENTS.get(id) ?? [];
  const derived = [];
  if (k.decayFrom) {
    let p = k.points;
    const at = pausedAt(id) ?? Date.now();
    const periods = Math.floor((at - Date.parse(k.decayFrom)) / (30 * DAY));
    // Decay alone stops at 0 (ADR 0041, amendment 2).
    for (let n = 1; n <= periods && p > 0; n++) {
      const after = Math.max(0, p - 10);
      derived.unshift({ at: new Date(Date.parse(k.decayFrom) + n * 30 * DAY).toISOString(), kind: 'DECAY', delta: after - p, pointsAfter: after, streakAfter: k.streak, emoteId: null, emoteName: null, derived: true });
      p = after;
    }
  }
  const events = [...derived, ...stored].slice(0, Math.min(Math.max(first ?? 50, 1), 200));
  const oldest = events.at(-1);
  const series = [
    ...(oldest ? [{ at: oldest.at, points: oldest.pointsAfter - oldest.delta }] : []),
    ...events.slice().reverse().map((e) => ({ at: e.at, points: e.pointsAfter })),
    { at: new Date().toISOString(), points: karmaOf(id).points },
  ];
  return { events, series };
}
/** An account's standing as `myKarma` / `accountKarma` answer it: decay worked out from the last upload, frozen while paused. */
export function karmaOf(id) {
  const k = KARMA.get(id) ?? blank();
  const paused = pausedAt(id);
  const at = paused ?? Date.now();
  const periods = k.decayFrom ? Math.floor((at - Date.parse(k.decayFrom)) / (30 * DAY)) : 0;
  const points = k.points <= 0 ? k.points : Math.max(0, k.points - 10 * periods);
  const nextDecayAt = k.decayFrom && points > 0 && paused === null ? new Date(Date.parse(k.decayFrom) + (periods + 1) * 30 * DAY).toISOString() : null;
  // Points from imports are part of the points, but don't count towards instant approval.
  const earnedPoints = Math.max(STANDING.floor, points - (k.fromImports ?? 0));
  return { points, earnedPoints, streak: k.streak, nextApprovalAdds: stepFor(k.streak + 1), threshold: STANDING.threshold, floor: STANDING.floor, instantApproval: paused !== null || earnedPoints >= STANDING.threshold, lastApprovedAt: k.lastApprovedAt, nextDecayAt, paused: paused !== null };
}
/** `accountInstantApproval` / `setInstantApproval`'s answer. */
export const instantFlagOf = (id) => ({ accountId: id, enabled: INSTANT_FLAG.has(id), since: INSTANT_FLAG.get(id)?.since ?? null, by: INSTANT_FLAG.get(id)?.by ?? null });
/** An upload to `id`: the decay clock starts again, unless paused. */
export function karmaUploaded(id) {
  if (INSTANT_FLAG.has(id)) return;
  const now = karmaOf(id);
  KARMA.set(id, { ...(KARMA.get(id) ?? blank()), points: now.points, decayFrom: new Date().toISOString() });
}
/** The rows one queue read lists before its order: the tab, search, uploader, personal use and the hints (`skip` leaves one out, for the facets). */
function queueRows(f, skip) {
  const tab = f.tab ?? 'PENDING';
  const q = (f.search ?? '').trim().toLowerCase();
  // PENDING holds private uploads too (ADR 0042); the deprecated PUBLIC is pending and not private,
  // LIMITED pending and private; PERSONAL (ADR 0039) lists approved emotes whose personal use is still pending.
  let rows = tab === 'RESOLVED' ? RESOLVED.slice()
    : tab === 'PERSONAL' ? personalPending()
    : PENDING.filter((e) => tab === 'PENDING' || (tab === 'PUBLIC') === (e.visibility !== 'PRIVATE'));
  if (f.personalUse) rows = rows.filter((e) => e.approvals?.personalUse === f.personalUse);
  if (q) rows = rows.filter((e) => e.name.toLowerCase().includes(q) || (e.owner?.displayName ?? '').toLowerCase().includes(q));
  if (f.uploaderId) rows = rows.filter((e) => e.owner?.id === f.uploaderId);
  return rows.filter((e) => hintsMatch(e, f, skip));
}
/** reviewQueueFacets (ADR 0046): the read's split by region, country and script, most first; each list ignores its own filter. */
export function reviewQueueFacets(v) {
  const f = v.filter ?? {};
  if (f.country && !/^[A-Za-z]{2}$/.test(String(f.country).trim())) return null;
  const tally = (rows, key) => {
    const m = new Map();
    for (const e of rows) m.set(key(e), (m.get(key(e)) ?? 0) + 1);
    return [...m].map(([k, count]) => ({ key: k, count })).sort((a, b) => b.count - a.count || a.key.localeCompare(b.key));
  };
  const placed = queueRows(f, 'place');
  return {
    regions: tally(placed, (e) => regionOf(UPLOAD_COUNTRY.get(e.id) ?? null)),
    countries: tally(placed, (e) => UPLOAD_COUNTRY.get(e.id) ?? 'UNKNOWN'),
    scripts: tally(queueRows(f, 'script'), (e) => scriptOf(e.name, e.tags ?? [])),
  };
}
export function reviewQueueAnswer(v) {
  const f = v.filter ?? {};
  const tab = f.tab ?? 'PENDING';
  if (f.country && !/^[A-Za-z]{2}$/.test(String(f.country).trim())) return { data: null, errors: [{ message: 'A country is a two-letter code such as DE.', extensions: { code: 'bad_country' } }] };
  let rows = queueRows(f);
  const resolved = tab === 'RESOLVED';
  const sort = f.sort ?? (resolved ? 'REVIEWED' : 'UPLOADED');
  const byText = sort === 'UPLOADER' || sort === 'NAME';
  // Times follow `order` (newest first by default) unless `descending` is given; names go A to Z.
  const desc = f.descending ?? (!byText && (v.order ?? 'NEWEST') === 'NEWEST');
  const key = (e) => (sort === 'NAME' ? e.name.toLowerCase() : sort === 'UPLOADER' ? (e.owner?.displayName ?? '').toLowerCase() : sort === 'REVIEWED' ? REVIEWED_AT.get(e.id) ?? '' : (REQUEUED.get(e.id) ?? e.createdAt));
  rows.sort((a, b) => (key(a) < key(b) ? -1 : key(a) > key(b) ? 1 : a.createdAt.localeCompare(b.createdAt)) * (desc && !byText ? -1 : 1));
  if (desc && byText) rows.reverse();
  // Newest first keeps the uploads sent back to the queue last (ADR 0024).
  if (desc && sort === 'UPLOADED') rows = [...rows.filter((e) => !REQUEUED.has(e.id)), ...rows.filter((e) => REQUEUED.has(e.id))];
  // Subscribers' uploads first, whatever the sort (a stable sort keeps the order within each group).
  rows.sort((a, b) => Number(isSub(b)) - Number(isSub(a)));
  const p = pageOf(rows, v);
  if (!p) return badCursor();
  const counts = { pending: PENDING.length, public: PENDING.filter((e) => e.visibility !== 'PRIVATE').length, limited: PENDING.filter((e) => e.visibility === 'PRIVATE').length, personal: personalPending().length };
  const subscriberIds = [...new Set(p.items.filter(isSub).map((e) => e.owner.id))];
  return { data: { reviewQueue: { total: rows.length, counts, items: p.items.map(withHints), next: p.next, subscriberIds } } };
}
export const REPORTS = [
  { id: 'R1', kind: 'EMOTE', reason: 'This is a copy of my emote.', reporterId: OTHERS[1].id, state: 'OPEN', createdAt: '2026-11-16T18:00:00.000Z', emote: ALL[5] },
  { id: 'R2', kind: 'EMOTE', reason: 'Spam', reporterId: OTHERS[0].id, state: 'OPEN', createdAt: '2026-11-16T19:30:00.000Z', emote: ALL[8] },
  { id: 'R3', kind: 'EMOTE', reason: 'Looks like the one from a well-known streamer.', reporterId: OTHERS[2].id, state: 'OPEN', createdAt: '2026-11-16T20:10:00.000Z', emote: ALL[5] },
  { id: 'R4', kind: 'EMOTE', reason: 'Not safe for chat.', reporterId: OTHERS[3].id, state: 'OPEN', createdAt: '2026-11-16T20:40:00.000Z', emote: ALL[5] },
  // Profile pictures (ADR 0054): `pictureOf` is the account whose current picture was reported; the picture itself is
  // read when asked (see `reportOut`), so it follows the account's pictures in the mock.
  { id: 'RP1', kind: 'PICTURE', reason: 'This is a photo of someone else, not them.', reporterId: OTHERS[2].id, state: 'OPEN', createdAt: '2026-11-17T08:15:00.000Z', emote: null, pictureOf: OTHERS[0].id },
  { id: 'RP2', kind: 'PICTURE', reason: 'Impersonates a streamer.', reporterId: OTHERS[3].id, state: 'OPEN', createdAt: '2026-11-17T09:40:00.000Z', emote: null, pictureOf: OTHERS[0].id },
  // Offline screens (ADR 0093), the same way with `screenOf`.
  { id: 'RO1', kind: 'OFFLINE_SCREEN', reason: 'This is a clip from someone else’s stream.', reporterId: OTHERS[2].id, state: 'OPEN', createdAt: '2026-11-17T10:05:00.000Z', emote: null, screenOf: OTHERS[0].id },
  { id: 'RO2', kind: 'OFFLINE_SCREEN', reason: 'Advert for a gambling site.', reporterId: OTHERS[3].id, state: 'OPEN', createdAt: '2026-11-17T11:20:00.000Z', emote: null, screenOf: OTHERS[0].id },
  { id: 'RO3', kind: 'OFFLINE_SCREEN', reason: 'Flashes really hard.', reporterId: OTHERS[4].id, state: 'OPEN', createdAt: '2026-11-17T12:00:00.000Z', emote: null, screenOf: OTHERS[1].id },
];
// An emote whose name is the problem, while it waits for review: it can be rejected alone.
if (PENDING[3]) REPORTS.push({ id: 'R5', kind: 'EMOTE', reason: 'The name is an insult.', reporterId: OTHERS[1].id, state: 'OPEN', createdAt: '2026-11-17T12:30:00.000Z', emote: PENDING[3] });
// Its owner deleted it since: the report stays open, and the emote says when it was deleted.
REPORTS.push({ id: 'R6', kind: 'EMOTE', reason: 'Someone’s photo without asking.', reporterId: OTHERS[2].id, state: 'OPEN', createdAt: '2026-11-17T13:00:00.000Z', emote: { ...ALL[10], deleted: { at: '2026-11-17T14:00:00.000Z', by: null } } });
/** Other accounts' emotes made from the same file (`Report.sameFile`): the most reported sample has two. */
export const sameFileOf = (e) => (e && e.id === ALL[5].id ? [ALL[3], ALL[7]] : []).map((o) => ({ id: o.id, name: o.name, state: o.state, deleted: !!o.deleted, owner: o.owner }));
/** The emote files takedowns blocked, newest first (`blockedEmoteFiles`); the old one knows only how the picture looks. */
export const BLOCKED_FILES = [
  { id: 'BF1', sha256: 'c4f1a09b27de5368'.repeat(4), reason: 'takedown: Stolen from another artist.', emoteId: ALL[9]?.id ?? null, emoteName: ALL[9]?.name ?? null, createdAt: '2026-12-20T16:20:00.000Z', by: OTHERS[1].id },
  { id: 'BF2', sha256: '07b3e8d2915cfa64'.repeat(4), reason: 'takedown: Personal photo of someone who asked for it to go.', emoteId: null, emoteName: null, createdAt: '2026-12-02T09:05:00.000Z', by: ME_ID },
  { id: 'BF3', sha256: null, reason: 'takedown: Hate symbol.', emoteId: null, emoteName: null, createdAt: '2026-10-11T12:00:00.000Z', by: null },
];
// Closed reports, for the account page's lists.
export const CLOSED_REPORTS = [
  { id: 'R0', kind: 'EMOTE', reason: 'Wrong tag.', reporterId: OTHERS[1].id, state: 'DISMISSED', resolution: 'Fine as is.', createdAt: '2026-11-14T10:00:00.000Z', resolvedAt: '2026-11-14T12:00:00.000Z', emote: ALL[5], picture: null },
  { id: 'RP0', kind: 'PICTURE', reason: 'Looks like a stolen drawing.', reporterId: OTHERS[1].id, state: 'DISMISSED', resolution: 'The picture was deleted.', createdAt: '2026-11-13T10:00:00.000Z', resolvedAt: '2026-11-13T18:00:00.000Z', emote: null, picture: null, aboutAccount: OTHERS[0].id },
];
// ---- The two approvals (ADR 0039) -------------------------------------------------------------------
/** Every emote the mock knows, one entry per id. */
export const knownEmote = (id) => PENDING.find((e) => e.id === id) ?? RESOLVED.find((e) => e.id === id) ?? findEmote(id);
const keepVisibility = (e) => {
  // The listing follows the review (the database trigger): unlisted unless private or approved for listing.
  if (e.visibility !== 'PRIVATE') e.visibility = e.approvals.publicListing === 'APPROVED' ? 'PUBLIC' : 'UNLISTED';
  e.flags.private = e.visibility === 'PRIVATE';
};
/** Decides the public listing: the emote can be used either way (`state` approved), listed only on APPROVED. */
export function decideListing(e, to) {
  e.approvals = { ...(e.approvals ?? { personalUse: 'PENDING', listingRequested: true }), publicListing: to };
  if (e.state === 'PENDING') {
    e.state = 'APPROVED';
    const at = PENDING.indexOf(e);
    if (at >= 0) PENDING.splice(at, 1);
    REVIEWED_AT.set(e.id, new Date().toISOString());
    if (!RESOLVED.includes(e)) RESOLVED.unshift(e);
  }
  keepVisibility(e);
}
export function decidePersonal(e, to) {
  e.approvals = { ...(e.approvals ?? { publicListing: 'PENDING', listingRequested: true }), personalUse: to };
}
/** Refuses an emote outright: rejected, both approvals denied. */
export function rejectOutright(e) {
  const at = PENDING.indexOf(e);
  if (at >= 0) PENDING.splice(at, 1);
  e.state = 'REJECTED';
  e.approvals = { publicListing: 'DENIED', personalUse: 'DENIED', listingRequested: true };
  keepVisibility(e);
  REVIEWED_AT.set(e.id, new Date().toISOString());
  if (!RESOLVED.includes(e)) RESOLVED.unshift(e);
}
/** Personal emotes can't be wider than 3:1 (ADR 0043). */
export const TOO_WIDE = "Personal emotes can't be wider than 3:1.";
export const tooWide = (e) => {
  const f = e.files?.find((x) => x.name.startsWith('1x')) ?? e.files?.[0];
  return !!f && f.height > 0 && f.width > 3 * f.height;
};
export const APPROVALS_BAD = 'Decide the public listing, personal use, or both.';
/** Why a verdict is refused (`not_pending`) when the reviewer had another name or other tags on screen; null when not. `tags` left out don't count. */
export const changedSince = (e, name, tags) => {
  if (name != null && name !== e.name) return 'This emote was renamed since you opened it. Reload it to see its new name.';
  const set = (list) => JSON.stringify([...new Set(list ?? [])].sort());
  return tags != null && set(tags) !== set(e.tags) ? "This emote's tags changed since you opened it. Reload it to see them." : null;
};
/** The same for one emote of a batch (`seen`). */
export const seenOther = (v, e) => {
  const s = (v.seen ?? []).find((x) => x.id === e.id);
  return s ? changedSince(e, s.name, s.tags) : null;
};
/**
 * reviewApprovals (apps/api/src/moderation.rs): up to 100 emotes, each part APPROVE or DENY. `onlyPending`
 * (default true) skips a part that is no longer pending; an emote with nothing left to do is `not_pending`.
 * Needs emotes.review for the listing and emotes.review_personal for personal use (the mock admin holds both).
 */
export function reviewApprovals(v, perms, notify) {
  const ids = batchIds(v.ids);
  if (!ids.length || ids.length > 100) return { error: ['Pick 1 to 100 at a time.', 'bad_batch'] };
  const input = v.input ?? {};
  const listing = input.publicListing ?? null;
  const personal = input.personalUse ?? null;
  const reason = (input.reason ?? '').trim();
  if (!listing && !personal) return { error: [APPROVALS_BAD, 'bad_approvals'] };
  // A reason is optional, also for a denial (ADR 0046); a long one is refused.
  if ([...reason].length > 500) return { error: ['Reasons can be up to 500 characters. The uploader will see it.', 'bad_reason'] };
  if (listing && !perms.listing) return { error: ['Requires emotes.review.', 'forbidden'] };
  if (personal && !perms.personal) return { error: ['Requires emotes.review_personal.', 'forbidden'] };
  const onlyPending = input.onlyPending ?? true;
  const done = [], failed = [];
  for (const id of ids) {
    const e = knownEmote(id);
    if (!e) { failed.push({ id, code: 'not_found', message: 'Not found.' }); continue; }
    if (e.state !== 'PENDING' && e.state !== 'APPROVED') { failed.push({ id, code: 'not_pending', message: 'Rejected and taken down emotes can’t be reviewed this way.' }); continue; }
    const other = seenOther(v, e);
    if (other) { failed.push({ id, code: 'not_pending', message: other }); continue; }
    const a = e.approvals ?? { publicListing: 'PENDING', personalUse: 'PENDING' };
    let personalTo = personal;
    let shapeDenied = false;
    if (personal === 'APPROVE' && tooWide(e)) {
      // Never approved for personal use when wider than 3:1: refused alone, denied beside a listing verdict.
      const listingGoes = listing && (!onlyPending || a.publicListing === 'PENDING') && a.publicListing !== (listing === 'APPROVE' ? 'APPROVED' : 'DENIED');
      if (!listingGoes) { failed.push({ id, code: 'personal_too_wide', message: TOO_WIDE }); continue; }
      personalTo = a.personalUse === 'DENIED' ? null : 'DENY';
      shapeDenied = true;
    }
    const doListing = listing && (!onlyPending || a.publicListing === 'PENDING') && a.publicListing !== (listing === 'APPROVE' ? 'APPROVED' : 'DENIED');
    const doPersonal = personalTo && (!onlyPending || a.personalUse === 'PENDING') && a.personalUse !== (personalTo === 'APPROVE' ? 'APPROVED' : 'DENIED');
    if (!doListing && !doPersonal) {
      failed.push({ id, code: 'not_pending', message: onlyPending ? 'This emote has already been reviewed and has nothing left pending.' : 'That emote is already decided that way.' });
      continue;
    }
    const first = doListing && a.publicListing === 'PENDING';
    if (doListing) decideListing(e, listing === 'APPROVE' ? 'APPROVED' : 'DENIED');
    if (doPersonal) decidePersonal(e, personalTo === 'APPROVE' ? 'APPROVED' : 'DENIED');
    const why = (doListing && listing === 'DENY') || (doPersonal && personal === 'DENY') ? reason || null : null;
    const after = { state: e.state.toLowerCase(), visibility: e.visibility.toLowerCase(), public_listing: e.approvals.publicListing.toLowerCase(), personal_use: e.approvals.personalUse.toLowerCase(), reason: why };
    logEmote(e.id, first ? 'emote.approved' : 'emote.approvals_changed', after);
    notify?.(e, first ? 'emote.approved' : 'emote.approvals_changed', { emote_id: e.id, name: e.name, visibility: after.visibility, public_listing: after.public_listing, personal_use: after.personal_use, reason: why, personal_reason: shapeDenied ? TOO_WIDE : null });
    done.push(id);
  }
  return { done, failed };
}
