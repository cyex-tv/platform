// Mock API: signed in/review. See ../mock-api.mjs.
import { ME_ID, ME_SUMMARY, OWNERS } from '../config.mjs';
import { GLOBAL } from '../set-data.mjs';
import { BLOCKED_FILES, CLOSED_REPORTS, FILE_EMOTES, INSTANT_FLAG, KARMA, KARMA_EVENTS, NSFW_REFUSAL, instantFlagOf, karmaHistoryOf, karmaOf, PENDING, REPORTS, REQUEUED, RESOLVED, REVIEW_REASONS, batchIds, changedSince, decideListing, duplicatesOf, personalPending, logEmote, deleteQueued, reviewApprovals, reviewQueueAnswer, reviewQueueFacets, sameFileOf, seenOther, setReviewReasons } from '../review.mjs';
import { NOTES } from '../account.mjs';
import { noteOff } from '../site.mjs';
import { anyEmote, err } from '../sets.mjs';
import { bugsWaiting } from '../bugs.mjs';
import { removeScreenOf, reportedScreen, screensReported } from '../offline-screens.mjs';
import { reportedPicture, removePictureOf } from '../avatars.mjs';

/** A report as the API answers it: a picture report names the picture its account shows now (null once none shows). */
const reportOut = (r) => {
  const { pictureOf, screenOf, aboutAccount, ...out } = r;
  return { picture: null, sameFile: sameFileOf(r.emote), offlineScreen: screenOf ? reportedScreen(screenOf) : null, ...out, ...(pictureOf ? { picture: reportedPicture(pictureOf) } : {}) };
};
/** Open reports: a picture report whose picture is gone is closed with it (as the API does). */
const openReports = () => REPORTS.filter((r) => (!r.pictureOf || reportedPicture(r.pictureOf)) && (!r.screenOf || reportedScreen(r.screenOf)));

// approveEmote and reviewEmotes decide the listing only (ADR 0039): no visibility or PUBLIC approves it,
// UNLISTED denies it, PRIVATE makes the emote private and approves it. Personal use waits in its own queue.
function settle(e, visibility) {
  if (visibility === 'PRIVATE') Object.assign(e, { visibility: 'PRIVATE', flags: { ...e.flags, private: true } });
  decideListing(e, visibility === 'UNLISTED' ? 'DENIED' : 'APPROVED');
}
// A notification to the mock account.
function tellAccount(kind, payload) {
  if (noteOff(kind)) return;
  NOTES.unshift({ id: `01JD8XREV${String(Date.now()).padStart(17, '0')}`, kind, payload: JSON.stringify(payload), createdAt: new Date().toISOString(), read: false });
}
// The owner's notification, when the owner is the mock account (the others have no inbox here).
function tell(e, kind, payload) {
  if (e.owner?.id !== ME_ID || noteOff(kind)) return;
  NOTES.unshift({ id: `01JD8XREV${String(Date.now()).padStart(17, '0')}`, kind, payload: JSON.stringify(payload), createdAt: new Date().toISOString(), read: false });
}

// The signed-in operations of this area, by operation name: null when the operation is not here.
export function signedInReview(op, body, v, ADMIN) {
  switch (op) {
    case 'AdminCounts':
      return {
        data: {
          ...(v.review === false ? {} : { reviewQueue: { total: PENDING.length, counts: { personal: personalPending().length } } }),
          ...(v.personal ? { personalQueue: { total: personalPending().length } } : {}),
          reportQueue: { total: openReports().length },
          ...(v.bugs ? { bugReportCounts: bugsWaiting() } : {}),
          ...(v.screens ? { reportedOfflineScreens: screensReported(REPORTS) } : {}),
          globalSet: { id: GLOBAL.id },
        },
      };
    case 'ReviewQueue':
      if (!ADMIN) return err('Requires emotes.review.', 'forbidden');
      return reviewQueueAnswer(v);
    case 'ReviewQueueFacets': {
      if (!ADMIN) return err('Requires emotes.review.', 'forbidden');
      const facets = reviewQueueFacets(v);
      if (!facets) return err('A country is a two-letter code such as DE.', 'bad_country');
      return { data: { reviewQueueFacets: facets } };
    }
    case 'Approve':
    case 'Reject': {
      const at = PENDING.findIndex((x) => x.id === v.id);
      if (at < 0) return err('Only pending emotes can be approved or rejected.', 'not_pending');
      const e = PENDING[at];
      const other = changedSince(e, v.seenName, v.seenTags);
      if (other) return err(other, 'not_pending');
      // The reason is optional (ADR 0046): left out, null or blank is none.
      const why = String(v.reason ?? '').trim();
      if (op === 'Reject' && why.length > 500) return err('Reasons can be up to 500 characters. The uploader will see it.', 'bad_reason');
      if (op === 'Approve') settle(e, v.visibility);
      else decideListing(e, 'DENIED');
      logEmote(e.id, 'emote.approved', { state: e.state.toLowerCase(), reason: why || null, visibility: e.visibility.toLowerCase(), public_listing: e.approvals.publicListing.toLowerCase() });
      if (op === 'Reject') tell(e, 'emote.approved', { emote_id: e.id, name: e.name, visibility: e.visibility.toLowerCase(), public_listing: 'denied', reason: why || null });
      return { data: { [op === 'Approve' ? 'approveEmote' : 'rejectEmote']: { id: e.id, state: e.state, visibility: e.visibility } } };
    }
    case 'ReviewEmotes': {
      if (!ADMIN) return err('Requires emotes.review.', 'forbidden');
      const ids = batchIds(v.ids);
      if (!ids.length || ids.length > 100) return err('Pick 1 to 100 at a time.', 'bad_batch');
      const reason = (v.reason ?? '').trim();
      // A denial's or a deletion's reason is optional (ADR 0046).
      if (v.verdict !== 'APPROVE' && reason.length > 500) return err('Reasons can be up to 500 characters. The uploader will see it.', 'bad_reason');
      if (v.verdict !== 'APPROVE' && v.visibility) return err('Only an approval takes a visibility.', 'bad_visibility');
      const done = [], failed = [];
      for (const id of ids) {
        // A deletion also takes one that waits for personal use only.
        const e = PENDING.find((x) => x.id === id) ?? (v.verdict === 'DELETE' ? personalPending().find((x) => x.id === id) : undefined);
        if (!e) {
          failed.push(RESOLVED.some((x) => x.id === id)
            ? { id, code: 'not_pending', message: 'Only pending emotes can be approved or rejected.' }
            : { id, code: 'not_found', message: 'Not found.' });
          continue;
        }
        const other = seenOther(v, e);
        if (other) {
          failed.push({ id, code: 'not_pending', message: other });
          continue;
        }
        if (v.verdict === 'DELETE') {
          deleteQueued(e);
          tell(e, 'emote.taken_down', { emote_id: e.id, name: e.name, reason: reason || null });
          done.push(id);
          continue;
        }
        if (v.verdict === 'APPROVE') settle(e, v.visibility);
        else decideListing(e, 'DENIED');
        logEmote(e.id, 'emote.approved', { state: e.state.toLowerCase(), reason: reason || null, visibility: e.visibility.toLowerCase() });
        done.push(id);
      }
      return { data: { reviewEmotes: { done, failed } } };
    }
    case 'ReviewApprovals':
    case 'EmoteReviewApprovals': {
      // The mock admin holds emotes.review and emotes.review_personal; anyone else holds neither.
      const out = reviewApprovals(v, { listing: !!ADMIN, personal: !!ADMIN }, tell);
      if (out.error) return err(...out.error);
      return { data: { reviewApprovals: out } };
    }
    case 'RequeueEmotes': {
      if (!ADMIN) return err('Requires emotes.review.', 'forbidden');
      const ids = batchIds(v.ids);
      if (!ids.length || ids.length > 100) return err('Pick 1 to 100 at a time.', 'bad_batch');
      const done = [], failed = [];
      for (const id of ids) {
        if (!PENDING.some((x) => x.id === id)) {
          failed.push(RESOLVED.some((x) => x.id === id) || anyEmote(id)
            ? { id, code: 'not_pending', message: 'Only pending emotes go back in the queue.' }
            : { id, code: 'not_found', message: 'Not found.' });
          continue;
        }
        REQUEUED.set(id, new Date().toISOString());
        logEmote(id, 'emote.requeued', {});
        done.push(id);
      }
      return { data: { requeueEmotes: { done, failed } } };
    }
    case 'SetEmoteFlags': {
      // The mock admin holds emotes.flags (and emotes.edit_any).
      if (!ADMIN) return err('Requires emotes.flags.', 'forbidden');
      const e = anyEmote(v.id) ?? PENDING.find((x) => x.id === v.id) ?? RESOLVED.find((x) => x.id === v.id);
      if (!e) return err('Not found.', 'not_found');
      if (v.input.nsfw === true) return err(NSFW_REFUSAL, 'nsfw_not_allowed');
      const before = { visibility: e.visibility.toLowerCase(), nsfw: e.flags.nsfw, zero_width: e.flags.zeroWidth };
      if (v.input.zeroWidth !== undefined && v.input.zeroWidth !== null) e.flags.zeroWidth = v.input.zeroWidth;
      // Saving clears an old NSFW mark (the API's review of it).
      e.flags.nsfw = false;
      // A visibility change moves the listing approval with it (ADR 0039): PUBLIC approves, UNLISTED denies.
      if (v.input.visibility) {
        e.visibility = v.input.visibility;
        if (e.visibility !== 'PRIVATE') decideListing(e, e.visibility === 'PUBLIC' ? 'APPROVED' : 'DENIED');
      }
      e.flags.private = e.visibility === 'PRIVATE';
      const after = { visibility: e.visibility.toLowerCase(), nsfw: e.flags.nsfw, zero_width: e.flags.zeroWidth };
      if (JSON.stringify(before) !== JSON.stringify(after)) logEmote(e.id, 'emote.flags_changed', { ...after, via: 'emotes.flags' });
      return { data: { setEmoteFlags: e } };
    }
    case 'EmoteDuplicates': {
      if (!ADMIN) return err('Requires emotes.review.', 'forbidden');
      const list = duplicatesOf(v.emoteId);
      if (!list) return err('Not found.', 'not_found');
      return { data: { emoteDuplicates: list } };
    }
    case 'ReviewReasons':
      if (!ADMIN) return err('Requires emotes.review or review.settings.', 'forbidden');
      return { data: { reviewReasons: REVIEW_REASONS } };
    case 'SetReviewReasons': {
      if (!ADMIN) return err('Requires review.settings.', 'forbidden');
      const out = [];
      for (const r of v.reasons ?? []) {
        const t = String(r).trim();
        if (!t || t.length > 200 || /[\u0000-\u001f]/.test(t)) return err('Each reason is 1 to 200 characters on one line.', 'bad_reason');
        if (!out.some((o) => o.toLowerCase() === t.toLowerCase())) out.push(t);
      }
      if (out.length > 12) return err('At most 12 ready reasons.', 'too_many_reasons');
      setReviewReasons(out);
      return { data: { setReviewReasons: out } };
    }
    case 'EmotesWithSameFile': {
      if (!/^[0-9a-fA-F]{64}$/.test(v.sha256 ?? '')) return err('Give a sha256 as 64 hex digits.', 'bad_sha256');
      const list = (FILE_EMOTES[v.sha256.toLowerCase()] ?? []).filter((e) => e.state === 'APPROVED' && e.visibility === 'PUBLIC');
      return { data: { emotesWithSameFile: list.slice(0, 3) } };
    }
    case 'AccountsByLogin': {
      if (!ADMIN) return err('Requires cosmetics.grant, roles.assign, roles.manage or users.view.', 'forbidden');
      const seen = new Set();
      const key = (l) => l.replace(/^@/, '').toLowerCase();
      const logins = (v.logins ?? []).map((l) => String(l).trim()).filter((l) => l && !seen.has(key(l)) && seen.add(key(l)));
      if (!logins.length || logins.length > 100) return err('Give 1 to 100 logins at a time.', 'bad_logins');
      const people = [ME_SUMMARY, ...OWNERS.filter((o) => o.id !== ME_ID)];
      return { data: { accountsByLogin: logins.map((login) => {
        const m = login.match(/^(?:(twitch|kick):)?@?([A-Za-z0-9_-]{1,40})$/i);
        if (!m) return { login, account: null, problem: 'bad_login' };
        const hit = people.find((p) => p.displayName.toLowerCase() === m[2].toLowerCase());
        return hit ? { login, account: hit, problem: null } : { login, account: null, problem: 'not_found' };
      }) } };
    }
    case 'DismissReports': {
      if (!ADMIN) return err('Requires emotes.review, emotes.takedown or reports.manage.', 'forbidden');
      const ids = batchIds(v.ids);
      if (!ids.length || ids.length > 100) return err('Pick 1 to 100 at a time.', 'bad_batch');
      const done = [], failed = [];
      for (const id of ids) {
        const at = REPORTS.findIndex((x) => x.id === id);
        if (at < 0) { failed.push({ id, code: 'not_open', message: 'That report was already resolved.' }); continue; }
        REPORTS.splice(at, 1);
        done.push(id);
      }
      return { data: { dismissReports: { done, failed } } };
    }
    case 'ReportQueue':
      return { data: { reportQueue: { total: openReports().length, items: openReports().map(reportOut) } } };
    // The files takedowns blocked (emotes.blocks_view), and taking one off that list (emotes.blocks_lift).
    case 'BlockedEmoteFiles': {
      if (!ADMIN) return err('Requires emotes.blocks_view.', 'forbidden');
      const sha = v.sha256 ? String(v.sha256).toLowerCase() : null;
      if (sha && !/^[0-9a-f]{64}$/.test(sha)) return err('Provide a SHA-256 hash as 64 hex digits.', 'bad_sha256');
      const rows = BLOCKED_FILES.filter((b) => !sha || b.sha256 === sha);
      const per = Math.min(Math.max(v.perPage ?? 50, 1), 100);
      const from = (Math.max(v.page ?? 1, 1) - 1) * per;
      const who = (id) => (id === ME_ID ? { id: ME_ID, displayName: ME_SUMMARY.displayName } : OWNERS.map((o) => ({ id: o.id, displayName: o.displayName })).find((o) => o.id === id) ?? null);
      return { data: { blockedEmoteFiles: { total: rows.length, items: rows.slice(from, from + per).map(({ by, ...b }) => ({ ...b, createdBy: who(by) })) } } };
    }
    case 'LiftEmoteFileBlock': {
      if (!ADMIN) return err('Requires emotes.blocks_lift.', 'forbidden');
      const at = BLOCKED_FILES.findIndex((b) => b.id === v.id);
      if (at >= 0) BLOCKED_FILES.splice(at, 1);
      return { data: { liftEmoteFileBlock: at >= 0 } };
    }
    // Uploader karma (ADR 0041): the mock account's own, and staff reading and resetting anyone's.
    case 'MyKarma':
      return { data: { myKarma: karmaOf(ME_ID) } };
    // accountKarma and accountKarmaHistory are public (amendment 2): answered in mock-api.mjs.
    case 'MyKarmaHistory':
      return { data: { myKarma: karmaOf(ME_ID), myKarmaHistory: karmaHistoryOf(ME_ID, v.first) } };
    // The staff "Instant approval" flag (amendment 2): the mock admin holds uploads.grant_instant.
    case 'AccountInstantApproval':
      if (!ADMIN) return err('Requires uploads.grant_instant or users.karma.', 'forbidden');
      return { data: { accountInstantApproval: instantFlagOf(v.accountId) } };
    case 'SetInstantApproval':
      if (!ADMIN) return err('Requires uploads.grant_instant.', 'forbidden');
      if (!!v.enabled !== INSTANT_FLAG.has(v.accountId)) {
        if (v.enabled) INSTANT_FLAG.set(v.accountId, { since: new Date().toISOString(), by: ME_ID });
        else INSTANT_FLAG.delete(v.accountId);
        if (v.accountId === ME_ID) tellAccount('account.instant_approval', { enabled: !!v.enabled });
      }
      return { data: { setInstantApproval: instantFlagOf(v.accountId) } };
    case 'ResetAccountKarma':
      if (!ADMIN) return err('Requires users.karma_reset.', 'forbidden');
      {
        const before = karmaOf(v.accountId).points;
        KARMA.set(v.accountId, { points: 0, streak: 0, lastApprovedAt: null, decayFrom: null });
        KARMA_EVENTS.set(v.accountId, [{ at: new Date().toISOString(), kind: 'RESET', delta: -before, pointsAfter: 0, streakAfter: 0, emoteId: null, emoteName: null, derived: false }, ...(KARMA_EVENTS.get(v.accountId) ?? [])]);
      }
      return { data: { resetAccountKarma: karmaOf(v.accountId) } };
    case 'AccountReports': {
      if (!ADMIN) return err('Requires emotes.review or emotes.takedown.', 'forbidden');
      const all = [...openReports(), ...CLOSED_REPORTS].map(reportOut);
      const about = (r) => r.emote?.owner?.id === v.accountId || r.picture?.account?.id === v.accountId || REPORTS.find((x) => x.id === r.id)?.screenOf === v.accountId || CLOSED_REPORTS.find((c) => c.id === r.id)?.aboutAccount === v.accountId;
      return { data: { accountReports: { about: all.filter(about), by: all.filter((r) => r.reporterId === v.accountId) } } };
    }
    case 'ResolveReport': {
      const at = REPORTS.findIndex((x) => x.id === v.id);
      if (at < 0) return err('This report has already been resolved.', 'not_open');
      const r = REPORTS[at];
      if ((['TAKE_DOWN', 'REJECT_EMOTE', 'DELETE_EMOTE'].includes(v.action) && (r.pictureOf || r.screenOf)) || (v.action === 'REMOVE_PICTURE' && !r.pictureOf && !r.screenOf)) return err("That action doesn't fit this kind of report.", 'bad_report_action');
      if (v.action === 'REMOVE_PICTURE' && r.screenOf) {
        if (!ADMIN) return err('Requires offline_screens.remove.', 'forbidden');
        if (!removeScreenOf(r.screenOf, null, String(v.note ?? '').trim() || 'Removed after a report.')) return err('That offline screen is gone already. Dismiss the report.', 'screen_gone');
        for (let k = REPORTS.length - 1; k >= 0; k--) if (REPORTS[k].screenOf === r.screenOf) REPORTS.splice(k, 1);
      } else if (v.action === 'REMOVE_PICTURE') {
        // The picture goes for every account holding the file, the account is told, the file is blocked (ADR 0054).
        if (!ADMIN) return err('Requires avatars.remove.', 'forbidden');
        if (!reportedPicture(r.pictureOf)) return err('That picture is gone already. Dismiss the report.', 'picture_gone');
        removePictureOf(r.pictureOf, String(v.note ?? '').trim() || 'Removed after a report.');
        for (let k = REPORTS.length - 1; k >= 0; k--) if (REPORTS[k].pictureOf === r.pictureOf) REPORTS.splice(k, 1);
      } else {
        if (v.action === 'REJECT_EMOTE') {
          if (!PENDING.includes(r.emote)) return err('Only pending emotes can be approved or rejected.', 'not_pending');
          const other = changedSince(r.emote, v.seenName, v.seenTags);
          if (other) return err(other, 'not_pending');
          decideListing(r.emote, 'DENIED');
        }
        REPORTS.splice(at, 1);
        if (v.action !== 'DISMISS') for (let k = REPORTS.length - 1; k >= 0; k--) if (REPORTS[k].emote?.id === r.emote?.id) REPORTS.splice(k, 1);
      }
      return { data: { resolveReport: { id: r.id, state: v.action === 'DISMISS' ? 'DISMISSED' : 'ACTIONED' } } };
    }
    default:
      return null;
  }
}
