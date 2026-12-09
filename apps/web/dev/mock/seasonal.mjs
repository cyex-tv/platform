// Mock API: seasonal emotes (ADR 0063). See ../mock-api.mjs. Four seasons (one moving, one retired), three
// families with approved links, a review queue (a high score, a low one that needs two moderators, one waiting
// for its second approval, one without a score, one whose emote isn't listed yet), a reported link (pulled
// until a moderator keeps or rejects it) and a rejected one. The rules are the API's where they are cheap:
// own links can't be decided, a score below 70 needs a second, different moderator, a link is served only
// while approved, not pulled and its version is listed. The reads and changes of `seasonal.review` and
// `seasons.manage` are the mock's admin mode (MOCK_ADMIN=1). MOCK_SEASONAL_PERMIT=new|standing makes
// `seasonalPermit` refuse (account_too_new, not_in_good_standing). The signed-in operations are in
// signed-in/seasonal.mjs.
import { ME_ID, ME_SUMMARY, OWNERS } from './config.mjs';
import { ALL, MINE } from './emotes.mjs';
import { PENDING } from './review.mjs';
import { err } from './sets.mjs';

const MINUTE = 60_000;
const HOUR = 60 * MINUTE;
const DAY = 24 * HOUR;
const ago = (ms) => new Date(Date.now() - ms).toISOString();
const pad = (n) => String(n).padStart(17, '0');
export const who = (a) => (a ? { id: a.id, displayName: a.displayName, avatar: a.avatar } : null);

/** The limits of ADR 0063 (crates/shared/src/seasonal.rs). */
export const SECOND_REVIEW_BELOW = 70;
export const NEAR_IDENTICAL_FROM = 94; // within 4 dHash bits
export const FAMILY_MEMBERS_MAX = 200;
export const PENDING_PER_CREATOR = 20;
export const REASON_MAX = 500;

// ---- Seasons ----------------------------------------------------------------------------
const seasonId = (n) => `01JD8XSSN${pad(n)}`;
export const SEASONS = [
  { id: seasonId(1), key: 'christmas', name: 'Christmas', defaultStart: '12-01', defaultEnd: '12-26', moving: false, retired: false, years: [] },
  { id: seasonId(2), key: 'halloween', name: 'Halloween', defaultStart: '10-01', defaultEnd: '10-31', moving: false, retired: false,
    years: [{ year: 2026, startsOn: '2026-10-15', endsOn: '2026-11-02' }] },
  { id: seasonId(3), key: 'lunar_new_year', name: 'Lunar New Year', defaultStart: null, defaultEnd: null, moving: true, retired: false,
    years: [{ year: 2026, startsOn: '2026-02-17', endsOn: '2026-03-03' }, { year: 2027, startsOn: '2027-02-06', endsOn: '2027-02-20' }] },
  { id: seasonId(4), key: 'valentines', name: 'Valentine’s Day', defaultStart: '02-07', defaultEnd: '02-14', moving: false, retired: true, years: [] },
];
let nextSeason = SEASONS.length + 1;
export const newSeasonId = () => seasonId(nextSeason++);
export const seasonByKey = (key) => SEASONS.find((s) => s.key === key);
export const seasonById = (id) => SEASONS.find((s) => s.id === id);
export const seasonOut = (s) => ({ ...s, years: s.years.map((y) => ({ ...y })) });
/** By default start (moving ones last), as the API lists them. */
export const sortedSeasons = (list) =>
  [...list].sort((a, b) => (a.defaultStart === null) - (b.defaultStart === null) || String(a.defaultStart).localeCompare(String(b.defaultStart)) || a.name.localeCompare(b.name));

// ---- Emotes -----------------------------------------------------------------------------
export const emoteOf = (id) => ALL.find((e) => e.id === id) ?? MINE.find((e) => e.id === id) ?? PENDING.find((e) => e.id === id);
/** The version's own public listing is approved (a link can't be approved before). */
export const listed = (e) => !!e && e.state === 'APPROVED' && e.approvals?.publicListing === 'APPROVED' && e.visibility !== 'PRIVATE';

// ---- Families ---------------------------------------------------------------------------
const familyId = (n) => `01JD8XFAM${pad(n)}`;
export const FAMILIES = new Map();
let nextFamily = 1;
export function makeFamily(members) {
  const f = { id: familyId(nextFamily++), members: [...members] };
  FAMILIES.set(f.id, f);
  return f;
}
export const familyOfEmote = (emoteId) => [...FAMILIES.values()].find((f) => f.members.includes(emoteId)) ?? null;
/** The family of an emote; made (with the emote alone) when it has none. */
export const ensureFamily = (emoteId) => familyOfEmote(emoteId) ?? makeFamily([emoteId]);
export const familyOut = (f) => ({
  id: f.id,
  members: f.members.map(emoteOf).filter(Boolean).sort((a, b) => Date.parse(a.createdAt) - Date.parse(b.createdAt)),
});

// ---- Links ------------------------------------------------------------------------------
const hash = (s) => {
  let h = 2166136261;
  for (let i = 0; i < s.length; i++) h = Math.imul(h ^ s.charCodeAt(i), 16777619);
  return h >>> 0;
};
/** The 0 to 100 score of a pair, as the API rounds it (a dHash this many bits apart); null without a hash to compare. */
export const similarityOf = (versionId, originalId) => {
  const h = hash(`${versionId}>${originalId}`);
  if (h % 9 === 0) return null;
  const bits = (h >>> 4) % 33;
  return Math.floor((6400 - 100 * bits + 32) / 64);
};
export const needsSecond = (score) => score === null || score < SECOND_REVIEW_BELOW;

const linkId = (n) => `01JD8XLNK${pad(n)}`;
const reportId = (n) => `01JD8XRPT${pad(n)}`;
export const LINKS = [];
let nextLink = 1;
let nextReport = 1;
export const newLinkId = () => linkId(nextLink++);
export const newReportId = () => reportId(nextReport++);

/** A link as the mock keeps it: IDs of the emotes and the season, people as summaries. */
export function addLink(fields) {
  const now = new Date().toISOString();
  const l = {
    id: newLinkId(), state: 'PENDING', source: 'SUGGESTION', creator: null, firstReviewer: null, firstReviewedAt: null,
    secondReviewer: null, decidedBy: null, decidedAt: null, reason: null, pulledAt: null, reports: [], createdAt: now, queuedAt: now,
    ...fields,
  };
  l.familyId ??= ensureFamily(l.originalId).id;
  if (l.similarity === undefined) l.similarity = similarityOf(l.versionId, l.originalId);
  LINKS.push(l);
  return l;
}
export const linkById = (id) => LINKS.find((l) => l.id === id);
export const openReports = (l) => l.reports.filter((r) => r.state === 'open');
export const served = (l) => l.state === 'APPROVED' && !l.pulledAt && listed(emoteOf(l.versionId));

export const linkOut = (l) => ({
  id: l.id,
  state: l.state,
  season: seasonOut(seasonById(l.seasonId)),
  version: emoteOf(l.versionId) ?? null,
  original: emoteOf(l.originalId) ?? null,
  familyId: l.familyId,
  similarity: l.similarity,
  needsSecond: needsSecond(l.similarity),
  nearIdentical: l.similarity !== null && l.similarity >= NEAR_IDENTICAL_FROM,
  source: l.source,
  creator: who(l.creator),
  firstReviewer: who(l.firstReviewer),
  firstReviewedAt: l.firstReviewedAt,
  secondReviewer: who(l.secondReviewer),
  decidedBy: who(l.decidedBy),
  decidedAt: l.decidedAt,
  reason: l.reason,
  pulledAt: l.pulledAt,
  openReports: openReports(l).length,
  versionListed: listed(emoteOf(l.versionId)),
  fileChanged: false,
  served: served(l),
  createdAt: l.createdAt,
  queuedAt: l.queuedAt,
});

export const reportOut = (r) => ({ id: r.id, reporter: who(r.reporter), reason: r.reason, state: r.state, createdAt: r.createdAt, resolvedAt: r.resolvedAt });

// The emotes the seeds use: ALL[30] to ALL[44], none the mock account's (so none of the links is "yours").
const E = (i) => ALL[i].id;
const [OAK, NORA, MOTH, NOD, FERN, GATE, RAE] = OWNERS.slice(1, 8);
const F1 = makeFamily([E(30), E(31)]);
const F2 = makeFamily([E(34)]);
const F3 = makeFamily([E(36), E(37)]);
const christmas = seasonId(1);
const halloween = seasonId(2);
const seed = (fields) => addLink(fields);

// Approved and served: Christmas and Halloween versions of ALL[30] (and its copy), a Christmas one of ALL[34].
seed({ state: 'APPROVED', seasonId: christmas, versionId: E(32), originalId: E(30), familyId: F1.id, similarity: 83, creator: MOTH, decidedBy: NORA, decidedAt: ago(9 * DAY), createdAt: ago(10 * DAY), queuedAt: ago(10 * DAY) });
seed({ state: 'APPROVED', seasonId: halloween, versionId: E(33), originalId: E(30), familyId: F1.id, similarity: 61, source: 'UPLOAD', creator: NOD,
  firstReviewer: NORA, firstReviewedAt: ago(22 * DAY), secondReviewer: OAK, decidedBy: OAK, decidedAt: ago(21 * DAY), createdAt: ago(23 * DAY), queuedAt: ago(23 * DAY) });
seed({ state: 'APPROVED', seasonId: christmas, versionId: E(35), originalId: E(34), familyId: F2.id, similarity: 77, creator: FERN, decidedBy: OAK, decidedAt: ago(5 * DAY), createdAt: ago(6 * DAY), queuedAt: ago(6 * DAY) });
// The queue: a high score (one moderator is enough), a low one from an upload (two moderators), one with the first
// approval already given by someone else, one without a score, and one whose emote isn't listed yet.
seed({ seasonId: halloween, versionId: E(38), originalId: E(34), familyId: F2.id, similarity: 88, creator: NOD, createdAt: ago(2 * DAY), queuedAt: ago(2 * DAY) });
seed({ seasonId: christmas, versionId: E(39), originalId: E(30), familyId: F1.id, similarity: 52, source: 'UPLOAD', creator: FERN, createdAt: ago(DAY + 3 * HOUR), queuedAt: ago(DAY + 3 * HOUR) });
seed({ seasonId: christmas, versionId: E(40), originalId: E(36), familyId: F3.id, similarity: 38, creator: GATE, firstReviewer: NORA, firstReviewedAt: ago(5 * HOUR), createdAt: ago(DAY), queuedAt: ago(5 * HOUR) });
seed({ seasonId: halloween, versionId: E(41), originalId: E(36), familyId: F3.id, similarity: null, creator: RAE, createdAt: ago(6 * HOUR), queuedAt: ago(6 * HOUR) });
const unlisted = PENDING.find((e) => e.owner?.id !== ME_ID);
if (unlisted) seed({ seasonId: christmas, versionId: unlisted.id, originalId: E(34), familyId: F2.id, similarity: 71, source: 'UPLOAD', creator: unlisted.owner, createdAt: ago(40 * MINUTE), queuedAt: ago(40 * MINUTE) });
// Reported: approved, then pulled by a report until a moderator keeps or rejects it.
const reported = seed({ state: 'APPROVED', seasonId: halloween, versionId: E(42), originalId: E(36), familyId: F3.id, similarity: 91, creator: OAK, decidedBy: NORA, decidedAt: ago(4 * DAY),
  pulledAt: ago(3 * HOUR), createdAt: ago(5 * DAY), queuedAt: ago(5 * DAY) });
reported.reports.push({ id: newReportId(), reporter: RAE, reason: 'This is not a Halloween version, it is a different emote.', state: 'open', createdAt: ago(3 * HOUR), resolvedAt: null });
// Decided: a rejection.
seed({ state: 'REJECTED', seasonId: christmas, versionId: E(43), originalId: E(34), familyId: F2.id, similarity: 44, creator: GATE, decidedBy: NORA, decidedAt: ago(2 * DAY), reason: 'Not a seasonal version of this emote.', createdAt: ago(3 * DAY), queuedAt: ago(3 * DAY) });

// ---- Reads in all of the mock's modes ---------------------------------------------------
/** `seasonal.review` and `seasons.manage` are the mock's admin mode. */
export const needStaff = (admin, permission) => (admin ? null : err(`Requires ${permission}.`, 'forbidden'));
export const signedOutError = () => err('Sign in to use this.', 'signed_out');

/** Served links of a family, by season (in the seasons' order), then oldest first. */
const servedOfFamily = (f) => {
  const order = sortedSeasons(SEASONS).map((s) => s.id);
  return LINKS.filter((l) => l.familyId === f.id && served(l)).sort((a, b) => order.indexOf(a.seasonId) - order.indexOf(b.seasonId) || Date.parse(a.createdAt) - Date.parse(b.createdAt));
};
const side = (l, emote) => ({ linkId: l.id, season: seasonOut(seasonById(l.seasonId)), emote });

/** The operations anyone can ask (`Seasons`, `EmoteSeasonal`), and the refusal of the signed-in ones to someone signed out. */
const SIGNED_IN_ONLY = /\b(seasonalPermit|suggestSeasonalVersion|reportSeasonalLink|seasonalQueue|seasonalLink|seasonalCounts|approveSeasonalLink|rejectSeasonalLink|updateSeasonalLink|keepSeasonalLink|emoteFamily|emoteFamilySuggestions|addEmoteFamilyMember|removeEmoteFamilyMember|mergeEmoteFamilies|createSeason|updateSeason|setSeasonYear|clearSeasonYear|deleteSeason)\b/;
export function seasonalPublic(q, v, session, admin) {
  if (!session && SIGNED_IN_ONLY.test(q)) return signedOutError();
  const data = {};
  if (/\bseasons\s*\(/.test(q)) {
    if (v.includeRetired && !(session && admin)) return err('Requires seasons.manage or seasonal.review.', 'forbidden');
    data.seasons = sortedSeasons(SEASONS.filter((s) => v.includeRetired || !s.retired)).map(seasonOut);
  }
  if (/\bemoteSeasonal\s*\(/.test(q)) {
    const e = emoteOf(v.id);
    const visible = e && e.state === 'APPROVED' && e.visibility !== 'PRIVATE';
    const fam = visible ? familyOfEmote(e.id) : null;
    data.emoteSeasonal = {
      versions: fam ? servedOfFamily(fam).map((l) => side(l, emoteOf(l.versionId))) : [],
      versionOf: visible ? LINKS.filter((l) => l.versionId === e.id && served(l)).map((l) => side(l, emoteOf(l.originalId))) : [],
    };
  }
  return Object.keys(data).length ? { data } : null;
}

export { ME_ID, ME_SUMMARY, ago, DAY, HOUR };
