// Mock API: signed in/seasonal (ADR 0063). See ../seasonal.mjs for the data and the rules this follows.
import { ALL } from '../emotes.mjs';
import { err } from '../sets.mjs';
import {
  FAMILIES, FAMILY_MEMBERS_MAX, LINKS, ME_ID, ME_SUMMARY, PENDING_PER_CREATOR, REASON_MAX, SEASONS,
  addLink, emoteOf, ensureFamily, familyOfEmote, familyOut, linkById, linkOut, listed, makeFamily, needStaff, needsSecond,
  newReportId, newSeasonId, openReports, reportOut, seasonByKey, seasonById, seasonOut, served, similarityOf,
} from '../seasonal.mjs';

const now = () => new Date().toISOString();
const MANAGE = 'seasons.manage';
const REVIEW = 'seasonal.review';
const notFound = () => err('Not found.', 'not_found');
const bad = (message, code = 'invalid_input') => err(message, code);

/** A reason as the API stores it: trimmed, 1 to 500 characters. */
const cleanReason = (raw) => {
  const r = String(raw ?? '').trim();
  return r.length >= 1 && [...r].length <= REASON_MAX ? r : null;
};
/** A season name: spaces folded, 1 to 50 characters. */
const cleanName = (raw) => {
  const n = String(raw ?? '').split(/\s+/).filter(Boolean).join(' ');
  return n.length >= 1 && [...n].length <= 50 ? n : null;
};
const validKey = (k) => /^[a-z][a-z0-9_]{1,31}$/.test(k);
/** `MM-DD`, a day every year has (not 02-29). */
const validDay = (d) => {
  const m = /^(\d{2})-(\d{2})$/.exec(String(d ?? ''));
  if (!m) return false;
  const [mo, da] = [Number(m[1]), Number(m[2])];
  const days = [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31][mo - 1];
  return !!days && da >= 1 && da <= days;
};
/** `YYYY-MM-DD` as a UTC day number, or null. */
const dayNumber = (d) => {
  const m = /^(\d{4})-(\d{2})-(\d{2})$/.exec(String(d ?? ''));
  if (!m) return null;
  const t = Date.UTC(Number(m[1]), Number(m[2]) - 1, Number(m[3]));
  return new Date(t).toISOString().slice(0, 10) === d ? t / 86_400_000 : null;
};
const WINDOW = 'Days are MM-DD, a day every year has (not 02-29).';
const nameTaken = (key, name, exceptId) =>
  SEASONS.some((s) => s.id !== exceptId && (s.key === key || s.name.toLowerCase() === name.toLowerCase()));

/** The family of an emote may take `memberId`: a member (or an emote with no family) joins; a version linked to this family can't. */
const familyJoin = (emoteId, memberId) => {
  const fam = familyOfEmote(emoteId);
  const other = familyOfEmote(memberId);
  if (other && other !== fam) return err('That emote is in another family. Merge the two families instead.', 'family_conflict');
  if (LINKS.some((l) => l.versionId === memberId && l.state !== 'REJECTED' && l.familyId === fam?.id))
    return err('That emote is the original or one of its copies, not a seasonal version.', 'version_in_family');
  return null;
};

/** What the account may name in a link: a listed emote, one of its own, or anything for a reviewer. */
const nameable = (id, admin) => {
  const e = emoteOf(id);
  if (!e || e.flags?.private || e.visibility === 'PRIVATE' || e.state === 'REJECTED' || e.state === 'TAKEN_DOWN') return null;
  return e.state === 'APPROVED' || e.owner?.id === ME_ID || admin ? e : null;
};

/** A link someone else made, for a moderator to decide: not the caller's own link or version. */
const decidable = (id) => {
  const l = linkById(id);
  if (!l) return { error: notFound() };
  if (l.creator?.id === ME_ID || emoteOf(l.versionId)?.owner?.id === ME_ID)
    return { error: err('You made this link or own its version, so another moderator reviews it.', 'own_link') };
  return { link: l };
};
const pending = (l) => (l.state === 'PENDING' ? null : err('This link was decided already.', 'link_not_pending'));

/** Reports on a link close with a verdict. */
const closeReports = (l, state) => {
  for (const r of openReports(l)) Object.assign(r, { state, resolvedAt: now() });
};

// The signed-in operations of this area, by operation name: null when the operation is not here.
export function signedInSeasonal(op, body, v, ADMIN) {
  switch (op) {
    case 'SeasonalPermit': {
      const mode = process.env.MOCK_SEASONAL_PERMIT;
      const free = { reviewer: ADMIN, allowedFrom: null };
      if (!ADMIN && mode === 'new') {
        const from = new Date(Date.now() + 5 * 86_400_000).toISOString();
        return { data: { seasonalPermit: { allowed: false, code: 'account_too_new', message: 'Accounts can suggest seasonal versions once they are 14 days old.', reviewer: false, allowedFrom: from } } };
      }
      if (!ADMIN && mode === 'standing')
        return { data: { seasonalPermit: { allowed: false, code: 'not_in_good_standing', message: 'Your account can’t suggest seasonal versions right now.', reviewer: false, allowedFrom: null } } };
      return { data: { seasonalPermit: { allowed: true, code: null, message: null, ...free } } };
    }
    case 'SuggestSeasonalVersion': {
      const i = v.input ?? {};
      const mode = process.env.MOCK_SEASONAL_PERMIT;
      if (!ADMIN && mode === 'new') return err('Accounts can suggest seasonal versions once they are 14 days old.', 'account_too_new');
      if (!ADMIN && mode === 'standing') return err('Your account can’t suggest seasonal versions right now.', 'not_in_good_standing');
      const season = seasonByKey(String(i.season ?? ''));
      if (!season || season.retired) return err('Pick one of the seasons listed.', 'unknown_season');
      const version = nameable(i.versionId, ADMIN);
      const original = nameable(i.originalId, ADMIN);
      if (!version || !original) return notFound();
      if (version.id === original.id) return err('That emote is the original or one of its copies, not a seasonal version.', 'version_in_family');
      if (LINKS.filter((l) => l.creator?.id === ME_ID && l.state === 'PENDING').length >= PENDING_PER_CREATOR)
        return err('You have 20 seasonal versions waiting for review. Wait until some are reviewed.', 'too_many_seasonal_links');
      if (familyOfEmote(original.id)?.members.includes(version.id) || familyOfEmote(version.id)?.members.includes(original.id))
        return err('That emote is the original or one of its copies, not a seasonal version.', 'version_in_family');
      if (version.host === original.host) return err('That’s the same picture as the original, not a seasonal version.', 'version_same_file');
      if (LINKS.some((l) => l.versionId === version.id && l.seasonId === season.id && l.state !== 'REJECTED'))
        return err('That emote is already a version for this season, or waiting for review as one.', 'link_exists');
      const l = addLink({ seasonId: season.id, versionId: version.id, originalId: original.id, creator: ME_SUMMARY, source: 'SUGGESTION' });
      return { data: { suggestSeasonalVersion: linkOut(l) } };
    }
    case 'ReportSeasonalLink': {
      const reason = cleanReason(v.reason);
      if (!reason) return err('Enter a reason between 1 and 500 characters.', 'bad_reason');
      const l = linkById(v.id);
      if (!l || !served(l)) return notFound();
      if (l.reports.some((r) => r.state === 'open' && r.reporter?.id === ME_ID))
        return err('You’ve already reported this seasonal version. A moderator will review it.', 'already_reported');
      l.reports.push({ id: newReportId(), reporter: ME_SUMMARY, reason, state: 'open', createdAt: now(), resolvedAt: null });
      l.pulledAt = now();
      return { data: { reportSeasonalLink: true } };
    }
    case 'SeasonalQueue': {
      const no = needStaff(ADMIN, REVIEW);
      if (no) return no;
      const section = v.section ?? 'PENDING';
      const at = (l) => Date.parse(l.queuedAt);
      const rows = {
        PENDING: () => LINKS.filter((l) => l.state === 'PENDING' && !l.firstReviewer).sort((a, b) => at(a) - at(b)),
        SECOND_APPROVAL: () => LINKS.filter((l) => l.state === 'PENDING' && l.firstReviewer).sort((a, b) => at(a) - at(b)),
        REPORTED: () => LINKS.filter((l) => l.state !== 'REJECTED' && (l.pulledAt || openReports(l).length)).sort((a, b) => Date.parse(b.pulledAt ?? b.queuedAt) - Date.parse(a.pulledAt ?? a.queuedAt)),
        DECIDED: () => LINKS.filter((l) => l.decidedAt && l.state !== 'PENDING').sort((a, b) => Date.parse(b.decidedAt) - Date.parse(a.decidedAt)),
      }[section]?.();
      if (!rows) return bad('Unknown section.');
      const perPage = Math.min(100, Math.max(1, v.perPage ?? 50));
      const page = Math.max(1, v.page ?? 1);
      return { data: { seasonalQueue: { items: rows.slice((page - 1) * perPage, page * perPage).map(linkOut), total: rows.length, page, perPage } } };
    }
    case 'SeasonalLink': {
      const no = needStaff(ADMIN, REVIEW);
      if (no) return no;
      const l = linkById(v.id);
      if (!l) return { data: { seasonalLink: null } };
      return {
        data: {
          seasonalLink: {
            link: linkOut(l),
            family: familyOut(FAMILIES.get(l.familyId) ?? ensureFamily(l.originalId)),
            reports: [...l.reports].sort((a, b) => Date.parse(b.createdAt) - Date.parse(a.createdAt)).map(reportOut),
            otherLinks: LINKS.filter((o) => o.versionId === l.versionId && o.id !== l.id && o.state !== 'REJECTED').map(linkOut),
          },
        },
      };
    }
    case 'SeasonalCounts': {
      const no = needStaff(ADMIN, REVIEW);
      if (no) return no;
      return {
        data: {
          seasonalCounts: {
            pending: LINKS.filter((l) => l.state === 'PENDING' && !l.firstReviewer).length,
            secondApproval: LINKS.filter((l) => l.state === 'PENDING' && l.firstReviewer).length,
            reported: LINKS.filter((l) => l.state !== 'REJECTED' && (l.pulledAt || openReports(l).length)).length,
          },
        },
      };
    }
    case 'ApproveSeasonalLink': {
      const no = needStaff(ADMIN, REVIEW);
      if (no) return no;
      const { link: l, error } = decidable(v.id);
      if (error) return error;
      const notPending = pending(l);
      if (notPending) return notPending;
      if (!listed(emoteOf(l.versionId)))
        return err('Approve the version emote for the public listing first. A seasonal link never shows an unreviewed picture.', 'version_not_listed');
      if (needsSecond(l.similarity)) {
        if (!l.firstReviewer) {
          // The first of two approvals: it stays pending ("1 of 2").
          Object.assign(l, { firstReviewer: ME_SUMMARY, firstReviewedAt: now(), queuedAt: now() });
          return { data: { approveSeasonalLink: linkOut(l) } };
        }
        if (l.firstReviewer.id === ME_ID) return err('You approved this link already. Its similarity is low, so a second moderator decides it.', 'second_moderator_needed');
        l.secondReviewer = ME_SUMMARY;
      }
      Object.assign(l, { state: 'APPROVED', decidedBy: ME_SUMMARY, decidedAt: now() });
      return { data: { approveSeasonalLink: linkOut(l) } };
    }
    case 'RejectSeasonalLink': {
      const no = needStaff(ADMIN, REVIEW);
      if (no) return no;
      const { link: l, error } = decidable(v.id);
      if (error) return error;
      let reason = null;
      if (v.reason !== null && v.reason !== undefined) {
        reason = cleanReason(v.reason);
        if (!reason) return err('Enter a reason between 1 and 500 characters.', 'bad_reason');
      }
      if (l.state === 'REJECTED') return err('This link was decided already.', 'link_not_pending');
      closeReports(l, 'rejected');
      Object.assign(l, { state: 'REJECTED', decidedBy: ME_SUMMARY, decidedAt: now(), reason, pulledAt: null });
      return { data: { rejectSeasonalLink: linkOut(l) } };
    }
    case 'UpdateSeasonalLink': {
      const no = needStaff(ADMIN, REVIEW);
      if (no) return no;
      const i = v.input ?? {};
      if (!i.season && !i.originalId) return bad('Give a new season, a new original or both.');
      const season = i.season ? seasonByKey(i.season) : null;
      if (i.season && (!season || season.retired)) return err('Pick one of the seasons listed.', 'unknown_season');
      const original = i.originalId ? nameable(i.originalId, true) : null;
      if (i.originalId && !original) return notFound();
      const { link: l, error } = decidable(v.id);
      if (error) return error;
      if (l.state === 'REJECTED') return err('This link was decided already.', 'link_not_pending');
      const seasonId = season?.id ?? l.seasonId;
      const originalId = original?.id ?? l.originalId;
      if (seasonId === l.seasonId && originalId === l.originalId) return bad('That’s the season and original the link has already.');
      if (originalId === l.versionId) return err('That emote is the original or one of its copies, not a seasonal version.', 'version_in_family');
      if (LINKS.some((o) => o.id !== l.id && o.versionId === l.versionId && o.seasonId === seasonId && o.state !== 'REJECTED'))
        return err('That emote is already a version for this season, or waiting for review as one.', 'link_exists');
      // Back to review with every approval gone and the score worked out again.
      Object.assign(l, {
        seasonId, originalId, familyId: ensureFamily(originalId).id, similarity: similarityOf(l.versionId, originalId), state: 'PENDING',
        firstReviewer: null, firstReviewedAt: null, secondReviewer: null, decidedBy: null, decidedAt: null, reason: null, queuedAt: now(),
      });
      return { data: { updateSeasonalLink: linkOut(l) } };
    }
    case 'KeepSeasonalLink': {
      const no = needStaff(ADMIN, REVIEW);
      if (no) return no;
      const { link: l, error } = decidable(v.id);
      if (error) return error;
      if (l.state === 'REJECTED') return err('This link was decided already.', 'link_not_pending');
      if (!l.pulledAt && !openReports(l).length) return err('This link has no open reports.', 'link_not_reported');
      closeReports(l, 'kept');
      l.pulledAt = null;
      return { data: { keepSeasonalLink: linkOut(l) } };
    }
    case 'EmoteFamily': {
      const no = needStaff(ADMIN, REVIEW);
      if (no) return no;
      const f = familyOfEmote(v.emoteId);
      return { data: { emoteFamily: f ? familyOut(f) : null } };
    }
    case 'EmoteFamilySuggestions': {
      const no = needStaff(ADMIN, REVIEW);
      if (no) return no;
      const e = emoteOf(v.emoteId);
      const members = new Set(familyOfEmote(v.emoteId)?.members ?? []);
      if (!e) return { data: { emoteFamilySuggestions: [] } };
      // The same file first, then a similar name or a close picture; at most 24.
      const stem = e.name.toLowerCase().slice(0, 4);
      const hits = ALL.filter((o) => o.id !== e.id && !members.has(o.id) && o.state === 'APPROVED' && o.visibility === 'PUBLIC' && !familyOfEmote(o.id))
        .map((o) => ({ emote: o, sameFile: o.host === e.host, similarity: similarityOf(o.id, e.id) }))
        .filter((s) => s.sameFile || o_close(s) || s.emote.name.toLowerCase().startsWith(stem))
        .sort((a, b) => Number(b.sameFile) - Number(a.sameFile) || (b.similarity ?? -1) - (a.similarity ?? -1))
        .slice(0, 24);
      return { data: { emoteFamilySuggestions: hits } };
    }
    case 'AddEmoteFamilyMember': {
      const no = needStaff(ADMIN, REVIEW);
      if (no) return no;
      if (!emoteOf(v.emoteId) || !emoteOf(v.memberId)) return notFound();
      if (v.emoteId === v.memberId) return bad('An emote is in its own family already.');
      const refused = familyJoin(v.emoteId, v.memberId);
      if (refused) return refused;
      const f = ensureFamily(v.emoteId);
      if (f.members.includes(v.memberId)) return { data: { addEmoteFamilyMember: familyOut(f) } };
      if (f.members.length >= FAMILY_MEMBERS_MAX) return err('This family is full.', 'family_full');
      f.members.push(v.memberId);
      return { data: { addEmoteFamilyMember: familyOut(f) } };
    }
    case 'RemoveEmoteFamilyMember': {
      const no = needStaff(ADMIN, REVIEW);
      if (no) return no;
      const f = familyOfEmote(v.emoteId);
      if (!f) return notFound();
      f.members = f.members.filter((m) => m !== v.emoteId);
      return { data: { removeEmoteFamilyMember: familyOut(f) } };
    }
    case 'MergeEmoteFamilies': {
      const no = needStaff(ADMIN, REVIEW);
      if (no) return no;
      const into = familyOfEmote(v.intoEmoteId);
      const from = familyOfEmote(v.fromEmoteId);
      if (!into || !from) return notFound();
      if (into === from) return bad('Those emotes are in the same family.');
      if (new Set([...into.members, ...from.members]).size > FAMILY_MEMBERS_MAX) return err('This family is full.', 'family_full');
      into.members.push(...from.members);
      for (const l of LINKS) if (l.familyId === from.id) l.familyId = into.id;
      FAMILIES.delete(from.id);
      return { data: { mergeEmoteFamilies: familyOut(into) } };
    }
    case 'CreateSeason': {
      const no = needStaff(ADMIN, MANAGE);
      if (no) return no;
      const i = v.input ?? {};
      const key = String(i.key ?? '').trim();
      if (!validKey(key)) return err('A key is 2 to 32 of a-z, 0-9 and _, starting with a letter.', 'bad_season');
      const name = cleanName(i.name);
      if (!name) return err('A season name is 1 to 50 characters.', 'bad_season');
      const days = dayWindow(i.defaultStart, i.defaultEnd);
      if (days.error) return days.error;
      if (nameTaken(key, name)) return err('Another season has that key or name.', 'season_key_taken');
      const s = { id: newSeasonId(), key, name, defaultStart: days.start, defaultEnd: days.end, moving: days.start === null, retired: false, years: [] };
      SEASONS.push(s);
      return { data: { createSeason: seasonOut(s) } };
    }
    case 'UpdateSeason': {
      const no = needStaff(ADMIN, MANAGE);
      if (no) return no;
      const i = v.input ?? {};
      const s = seasonById(v.id);
      const name = i.name === undefined || i.name === null ? null : cleanName(i.name);
      if (i.name !== undefined && i.name !== null && !name) return err('A season name is 1 to 50 characters.', 'bad_season');
      const days = dayWindow(i.defaultStart, i.defaultEnd);
      if (days.error) return days.error;
      if (i.moving === true && days.start !== null) return err('A moving season has no default window: leave the days out.', 'bad_season');
      if (!s) return notFound();
      let { defaultStart, defaultEnd } = s;
      if (days.start !== null) [defaultStart, defaultEnd] = [days.start, days.end];
      else if (i.moving === true) [defaultStart, defaultEnd] = [null, null];
      else if (i.moving === false && s.defaultStart === null) return err('Give the default start and end to make a moving season fixed.', 'bad_season');
      if (name && nameTaken(s.key, name, s.id)) return err('Another season has that key or name.', 'season_key_taken');
      Object.assign(s, { name: name ?? s.name, defaultStart, defaultEnd, moving: defaultStart === null, retired: i.retired ?? s.retired });
      return { data: { updateSeason: seasonOut(s) } };
    }
    case 'SetSeasonYear': {
      const no = needStaff(ADMIN, MANAGE);
      if (no) return no;
      const [a, b] = [dayNumber(v.startsOn), dayNumber(v.endsOn)];
      if (a === null || b === null) return err('Dates are YYYY-MM-DD.', 'bad_season');
      if (!(v.year >= 2000 && v.year <= 2200) || !String(v.startsOn).startsWith(`${v.year}-`) || b < a || b - a > 92)
        return err('The window starts in its year (2000 to 2200), ends on or after its start, and lasts at most 93 days.', 'bad_season');
      const s = seasonById(v.id);
      if (!s) return notFound();
      s.years = [...s.years.filter((y) => y.year !== v.year), { year: v.year, startsOn: v.startsOn, endsOn: v.endsOn }].sort((x, y) => x.year - y.year);
      return { data: { setSeasonYear: seasonOut(s) } };
    }
    case 'ClearSeasonYear': {
      const no = needStaff(ADMIN, MANAGE);
      if (no) return no;
      const s = seasonById(v.id);
      if (!s || !s.years.some((y) => y.year === v.year)) return notFound();
      s.years = s.years.filter((y) => y.year !== v.year);
      return { data: { clearSeasonYear: seasonOut(s) } };
    }
    case 'DeleteSeason': {
      const no = needStaff(ADMIN, MANAGE);
      if (no) return no;
      const s = seasonById(v.id);
      if (!s) return notFound();
      SEASONS.splice(SEASONS.indexOf(s), 1);
      let links = 0;
      for (let i = LINKS.length - 1; i >= 0; i--) if (LINKS[i].seasonId === s.id) (LINKS.splice(i, 1), links++);
      return { data: { deleteSeason: links } };
    }
    default:
      return null;
  }
}

/** A picture within 8 dHash bits (a score of 88 or more). */
const o_close = (s) => s.similarity !== null && s.similarity >= 88;

/** Both days or neither (a moving season); `error` when it is neither valid nor absent. */
function dayWindow(start, end) {
  const none = (x) => x === undefined || x === null;
  if (none(start) && none(end)) return { start: null, end: null };
  if (none(start) || none(end)) return { error: err('Give both the default start and end, or neither for a moving season.', 'bad_season') };
  if (!validDay(start) || !validDay(end)) return { error: err(WINDOW, 'bad_season') };
  return { start, end };
}


