// The mock's seasonal emotes (ADR 0063): the public reads, who may do what, the two-moderator rule below a
// score of 70, own links, a report pulling a link until it is kept, and the season rules.
import { spawn } from 'node:child_process';
import { createServer } from 'node:net';
import { afterAll, beforeAll, describe, expect, it } from 'vitest';

const freePort = () =>
  new Promise((resolve, reject) => {
    const srv = createServer();
    srv.once('error', reject);
    srv.listen(0, () => {
      const { port } = srv.address();
      srv.close(() => resolve(port));
    });
  });

const children = [];
async function start(env = {}) {
  const port = await freePort();
  const base = `http://localhost:${port}`;
  children.push(spawn(process.execPath, ['dev/mock-api.mjs'], { env: { ...process.env, PORT: String(port), ...env }, stdio: 'ignore' }));
  for (let i = 0; i < 100; i++) {
    try {
      await fetch(`${base}/mock/nothing`);
      return base;
    } catch {
      await new Promise((r) => setTimeout(r, 100));
    }
  }
  throw new Error('mock did not start');
}
let BASE;
let PLAIN;
beforeAll(async () => {
  BASE = await start();
  PLAIN = await start({ MOCK_SEASONAL_PERMIT: 'new' });
}, 20000);
afterAll(() => children.forEach((c) => c.kill()));

const OUT = '';
const SIGNED = 'mock_session=1';
const STAFF = 'mock_session=1; mock_admin=1';
const gql = async (base, query, variables = {}, cookie = STAFF) =>
  (await fetch(`${base}/v1/gql`, { method: 'POST', headers: { 'content-type': 'application/json', cookie }, body: JSON.stringify({ query, variables }) })).json();
const code = (r) => r.errors?.[0]?.extensions?.code;

const emote = (n) => `01JD8X${String(n).padStart(20, '0')}`;
const link = (n) => `01JD8XLNK${String(n).padStart(17, '0')}`;
const season = (n) => `01JD8XSSN${String(n).padStart(17, '0')}`;
const LINK = 'id state needsSecond similarity versionListed served openReports pulledAt firstReviewer { id } secondReviewer { id } decidedBy { id } reason season { key }';

const SEASONS = `query Seasons($includeRetired: Boolean! = false) { seasons(includeRetired: $includeRetired) { id key moving retired years { year startsOn endsOn } } }`;
const SEASONAL = `query EmoteSeasonal($id: String!) { emoteSeasonal(id: $id) { versions { linkId season { key } emote { id } } versionOf { linkId season { key } emote { id } } } }`;
const QUEUE = `query SeasonalQueue($section: SeasonalQueueSection! = PENDING) { seasonalQueue(section: $section) { total items { ${LINK} } } }`;
const COUNTS = `query SeasonalCounts { seasonalCounts { pending secondApproval reported } }`;
const APPROVE = `mutation ApproveSeasonalLink($id: String!) { approveSeasonalLink(id: $id) { ${LINK} } }`;
const REJECT = `mutation RejectSeasonalLink($id: String!, $reason: String) { rejectSeasonalLink(id: $id, reason: $reason) { ${LINK} } }`;
const UPDATE = `mutation UpdateSeasonalLink($id: String!, $input: SeasonalLinkChange!) { updateSeasonalLink(id: $id, input: $input) { ${LINK} original { id } } }`;
const KEEP = `mutation KeepSeasonalLink($id: String!) { keepSeasonalLink(id: $id) { ${LINK} } }`;
const SUGGEST = `mutation SuggestSeasonalVersion($input: SuggestSeasonalInput!) { suggestSeasonalVersion(input: $input) { ${LINK} } }`;
const REPORT = `mutation ReportSeasonalLink($id: String!, $reason: String!) { reportSeasonalLink(id: $id, reason: $reason) }`;
const PERMIT = `query SeasonalPermit { seasonalPermit { allowed code reviewer } }`;

describe('the public reads', () => {
  it('lists the seasons by their start, moving ones last, and keeps retired ones for staff', async () => {
    const r = (await gql(BASE, SEASONS, {}, OUT)).data.seasons;
    expect(r.map((s) => s.key)).toEqual(['halloween', 'christmas', 'lunar_new_year']);
    expect(r.at(-1).moving).toBe(true);
    const all = (await gql(BASE, SEASONS, { includeRetired: true })).data.seasons;
    expect(all.map((s) => s.key)).toContain('valentines');
    expect(code(await gql(BASE, SEASONS, { includeRetired: true }, SIGNED))).toBe('forbidden');
    expect(code(await gql(BASE, SEASONS, { includeRetired: true }, OUT))).toBe('forbidden');
  });

  it('shows only served versions, both ways, to anyone', async () => {
    const r = (await gql(BASE, SEASONAL, { id: emote(30) }, OUT)).data.emoteSeasonal;
    expect(r.versions.map((v) => v.season.key)).toEqual(['halloween', 'christmas']);
    expect(r.versionOf).toEqual([]);
    // The copy in the same family shows the same versions.
    expect((await gql(BASE, SEASONAL, { id: emote(31) }, OUT)).data.emoteSeasonal.versions).toHaveLength(2);
    const back = (await gql(BASE, SEASONAL, { id: emote(32) }, OUT)).data.emoteSeasonal;
    expect(back.versionOf.map((v) => v.season.key)).toEqual(['christmas']);
    expect((await gql(BASE, SEASONAL, { id: emote(1) }, OUT)).data.emoteSeasonal).toEqual({ versions: [], versionOf: [] });
  });
});

describe('who may', () => {
  it('keeps the review tab to staff and asks the signed out to sign in', async () => {
    expect(code(await gql(BASE, QUEUE, {}, SIGNED))).toBe('forbidden');
    expect(code(await gql(BASE, COUNTS, {}, SIGNED))).toBe('forbidden');
    expect(code(await gql(BASE, APPROVE, { id: link(4) }, SIGNED))).toBe('forbidden');
    expect(code(await gql(BASE, QUEUE, {}, OUT))).toBe('signed_out');
    expect(code(await gql(BASE, PERMIT, {}, OUT))).toBe('signed_out');
    expect(code(await gql(BASE, SUGGEST, { input: { versionId: emote(44), originalId: emote(34), season: 'christmas' } }, OUT))).toBe('signed_out');
  });

  it('answers the permit for the account, and refuses a new account a suggestion', async () => {
    expect((await gql(BASE, PERMIT, {}, STAFF)).data.seasonalPermit).toEqual({ allowed: true, code: null, reviewer: true });
    expect((await gql(PLAIN, PERMIT, {}, SIGNED)).data.seasonalPermit).toMatchObject({ allowed: false, code: 'account_too_new', reviewer: false });
    expect(code(await gql(PLAIN, SUGGEST, { input: { versionId: emote(44), originalId: emote(34), season: 'christmas' } }, SIGNED))).toBe('account_too_new');
  });
});

describe('the queue and its rules', () => {
  it('has a high and a low score waiting, one waiting for its second moderator, and counts them', async () => {
    const pending = (await gql(BASE, QUEUE)).data.seasonalQueue;
    const scores = pending.items.map((l) => l.similarity);
    expect(scores.some((s) => s !== null && s >= 70)).toBe(true);
    expect(scores.some((s) => s !== null && s < 70)).toBe(true);
    expect(pending.items.find((l) => l.id === link(4)).needsSecond).toBe(false);
    expect((await gql(BASE, QUEUE, { section: 'SECOND_APPROVAL' })).data.seasonalQueue.items.map((l) => l.id)).toEqual([link(6)]);
    expect((await gql(BASE, QUEUE, { section: 'REPORTED' })).data.seasonalQueue.items.map((l) => l.id)).toEqual([link(9)]);
    expect((await gql(BASE, COUNTS)).data.seasonalCounts).toEqual({ pending: pending.total, secondApproval: 1, reported: 1 });
  });

  it('approves a high score at once, and a low one only with a second, different moderator', async () => {
    const high = (await gql(BASE, APPROVE, { id: link(4) })).data.approveSeasonalLink;
    expect(high.state).toBe('APPROVED');
    expect(high.decidedBy).not.toBeNull();
    const first = (await gql(BASE, APPROVE, { id: link(5) })).data.approveSeasonalLink;
    expect(first.state).toBe('PENDING');
    expect(first.firstReviewer.id).toBeTruthy();
    expect(code(await gql(BASE, APPROVE, { id: link(5) }))).toBe('second_moderator_needed');
    // Someone else gave the first approval of link 6: this moderator's is the second.
    const second = (await gql(BASE, APPROVE, { id: link(6) })).data.approveSeasonalLink;
    expect(second.state).toBe('APPROVED');
    expect(second.secondReviewer.id).toBeTruthy();
    expect(code(await gql(BASE, APPROVE, { id: link(4) }))).toBe('link_not_pending');
  });

  it('never approves a link whose emote is not listed yet, and answers an unknown link', async () => {
    expect(code(await gql(BASE, APPROVE, { id: link(8) }))).toBe('version_not_listed');
    expect(code(await gql(BASE, APPROVE, { id: link(99) }))).toBe('not_found');
  });

  it('never lets you decide your own link', async () => {
    const made = (await gql(BASE, SUGGEST, { input: { versionId: emote(44), originalId: emote(34), season: 'christmas' } })).data.suggestSeasonalVersion;
    expect(made.state).toBe('PENDING');
    for (const [q, vars] of [[APPROVE, {}], [REJECT, { reason: 'No' }], [KEEP, {}], [UPDATE, { input: { season: 'halloween' } }]])
      expect(code(await gql(BASE, q, { id: made.id, ...vars })), q.slice(0, 20)).toBe('own_link');
  });

  it('refuses a suggestion that is not a version', async () => {
    const bad = (input) => gql(BASE, SUGGEST, { input });
    expect(code(await bad({ versionId: emote(44), originalId: emote(34), season: 'nope' }))).toBe('unknown_season');
    expect(code(await bad({ versionId: emote(44), originalId: emote(34), season: 'valentines' }))).toBe('unknown_season');
    expect(code(await bad({ versionId: emote(44), originalId: emote(44), season: 'christmas' }))).toBe('version_in_family');
    expect(code(await bad({ versionId: emote(31), originalId: emote(30), season: 'christmas' }))).toBe('version_in_family');
    expect(code(await bad({ versionId: emote(44), originalId: emote(34), season: 'christmas' }))).toBe('link_exists');
    expect(code(await bad({ versionId: emote(11), originalId: emote(34), season: 'christmas' }))).toBe('not_found');
  });

  it('rejects with a reason, and changes a live link back to review', async () => {
    expect(code(await gql(BASE, REJECT, { id: link(7), reason: '   ' }))).toBe('bad_reason');
    const gone = (await gql(BASE, REJECT, { id: link(7), reason: 'A different emote.' })).data.rejectSeasonalLink;
    expect(gone).toMatchObject({ state: 'REJECTED', reason: 'A different emote.' });
    expect(code(await gql(BASE, REJECT, { id: link(7) }))).toBe('link_not_pending');
    expect(code(await gql(BASE, UPDATE, { id: link(1), input: {} }))).toBe('invalid_input');
    const moved = (await gql(BASE, UPDATE, { id: link(1), input: { season: 'halloween' } })).data.updateSeasonalLink;
    expect(moved).toMatchObject({ state: 'PENDING', season: { key: 'halloween' }, served: false, decidedBy: null });
    expect(code(await gql(BASE, UPDATE, { id: link(1), input: { season: 'halloween' } }))).toBe('invalid_input');
  });
});

describe('reports', () => {
  it('pulls a link at once, so it is not reported twice, and keeping it serves it again', async () => {
    expect(code(await gql(BASE, REPORT, { id: link(2), reason: '' }, SIGNED))).toBe('bad_reason');
    expect(code(await gql(BASE, REPORT, { id: link(8), reason: 'Odd' }, SIGNED))).toBe('not_found');
    expect((await gql(BASE, REPORT, { id: link(2), reason: 'Not Halloween.' }, SIGNED)).data.reportSeasonalLink).toBe(true);
    expect(code(await gql(BASE, REPORT, { id: link(2), reason: 'Again' }, SIGNED))).toBe('not_found');
    expect((await gql(BASE, SEASONAL, { id: emote(30) }, OUT)).data.emoteSeasonal.versions.map((v) => v.linkId)).not.toContain(link(2));
    const kept = (await gql(BASE, KEEP, { id: link(2) })).data.keepSeasonalLink;
    expect(kept).toMatchObject({ pulledAt: null, openReports: 0, served: true });
    expect((await gql(BASE, SEASONAL, { id: emote(30) }, OUT)).data.emoteSeasonal.versions.map((v) => v.linkId)).toContain(link(2));
    expect(code(await gql(BASE, KEEP, { id: link(2) }))).toBe('link_not_reported');
  });

  it('closes the open reports of a rejected link', async () => {
    const r = (await gql(BASE, REJECT, { id: link(9), reason: 'Not a version.' })).data.rejectSeasonalLink;
    expect(r).toMatchObject({ state: 'REJECTED', openReports: 0 });
    expect((await gql(BASE, COUNTS)).data.seasonalCounts.reported).toBe(0);
  });
});

describe('families', () => {
  const FAM = `query EmoteFamily($emoteId: String!) { emoteFamily(emoteId: $emoteId) { id members { id } } }`;
  const ADD = `mutation AddEmoteFamilyMember($emoteId: String!, $memberId: String!) { addEmoteFamilyMember(emoteId: $emoteId, memberId: $memberId) { id members { id } } }`;
  const REMOVE = `mutation RemoveEmoteFamilyMember($emoteId: String!) { removeEmoteFamilyMember(emoteId: $emoteId) { id members { id } } }`;
  const MERGE = `mutation MergeEmoteFamilies($intoEmoteId: String!, $fromEmoteId: String!) { mergeEmoteFamilies(intoEmoteId: $intoEmoteId, fromEmoteId: $fromEmoteId) { id members { id } } }`;

  it('adds, refuses a member of another family, removes and merges', async () => {
    expect((await gql(BASE, FAM, { emoteId: emote(60) })).data.emoteFamily).toBeNull();
    const made = (await gql(BASE, ADD, { emoteId: emote(60), memberId: emote(61) })).data.addEmoteFamilyMember;
    expect(made.members).toHaveLength(2);
    expect(code(await gql(BASE, ADD, { emoteId: emote(34), memberId: emote(61) }))).toBe('family_conflict');
    // A version linked to the family is not one of its copies.
    expect(code(await gql(BASE, ADD, { emoteId: emote(30), memberId: emote(32) }))).toBe('version_in_family');
    const after = (await gql(BASE, MERGE, { intoEmoteId: emote(34), fromEmoteId: emote(60) })).data.mergeEmoteFamilies;
    expect(after.members).toHaveLength(3);
    expect((await gql(BASE, REMOVE, { emoteId: emote(61) })).data.removeEmoteFamilyMember.members).toHaveLength(2);
    expect(code(await gql(BASE, REMOVE, { emoteId: emote(2) }))).toBe('not_found');
    expect(code(await gql(BASE, FAM, { emoteId: emote(60) }, SIGNED))).toBe('forbidden');
  });
});

describe('seasons', () => {
  const CREATE = `mutation CreateSeason($input: SeasonInput!) { createSeason(input: $input) { id key name moving retired defaultStart defaultEnd years { year } } }`;
  const UPDATE_S = `mutation UpdateSeason($id: String!, $input: SeasonUpdate!) { updateSeason(id: $id, input: $input) { key name moving retired defaultStart defaultEnd } }`;
  const SET_YEAR = `mutation SetSeasonYear($id: String!, $year: Int!, $startsOn: String!, $endsOn: String!) { setSeasonYear(id: $id, year: $year, startsOn: $startsOn, endsOn: $endsOn) { years { year startsOn endsOn } } }`;
  const CLEAR_YEAR = `mutation ClearSeasonYear($id: String!, $year: Int!) { clearSeasonYear(id: $id, year: $year) { years { year } } }`;

  it('adds seasons with the key, name and day rules', async () => {
    const make = (input) => gql(BASE, CREATE, { input });
    expect(code(await make({ key: 'Not A Key', name: 'X' }))).toBe('bad_season');
    expect(code(await make({ key: 'spring', name: ' ' }))).toBe('bad_season');
    expect(code(await make({ key: 'spring', name: 'Spring', defaultStart: '03-20' }))).toBe('bad_season');
    expect(code(await make({ key: 'spring', name: 'Spring', defaultStart: '02-29', defaultEnd: '03-01' }))).toBe('bad_season');
    const ok = (await make({ key: 'spring', name: 'Spring', defaultStart: '03-20', defaultEnd: '05-31' })).data.createSeason;
    expect(ok).toMatchObject({ key: 'spring', moving: false, retired: false, years: [] });
    expect(code(await make({ key: 'other', name: 'spring' }))).toBe('season_key_taken');
    expect(code(await gql(BASE, CREATE, { input: { key: 'summer', name: 'Summer' } }, SIGNED))).toBe('forbidden');
    expect((await gql(BASE, CREATE, { input: { key: 'easter', name: 'Easter' } })).data.createSeason.moving).toBe(true);
  });

  it('renames, retires and dates seasons', async () => {
    expect((await gql(BASE, UPDATE_S, { id: season(1), input: { retired: true } })).data.updateSeason.retired).toBe(true);
    expect(code(await gql(BASE, SUGGEST, { input: { versionId: emote(50), originalId: emote(34), season: 'christmas' } }))).toBe('unknown_season');
    expect((await gql(BASE, UPDATE_S, { id: season(1), input: { retired: false, name: 'Christmas time' } })).data.updateSeason.name).toBe('Christmas time');
    expect(code(await gql(BASE, UPDATE_S, { id: season(1), input: { moving: true, defaultStart: '12-01', defaultEnd: '12-26' } }))).toBe('bad_season');
    expect((await gql(BASE, UPDATE_S, { id: season(1), input: { moving: true } })).data.updateSeason).toMatchObject({ moving: true, defaultStart: null });
    expect(code(await gql(BASE, UPDATE_S, { id: season(1), input: { moving: false } }))).toBe('bad_season');
    expect(code(await gql(BASE, UPDATE_S, { id: season(99), input: { name: 'X' } }))).toBe('not_found');

    const set = (year, startsOn, endsOn) => gql(BASE, SET_YEAR, { id: season(3), year, startsOn, endsOn });
    expect((await set(2028, '2028-01-26', '2028-02-09')).data.setSeasonYear.years.map((y) => y.year)).toEqual([2026, 2027, 2028]);
    expect(code(await set(2028, '2028-13-01', '2028-02-09'))).toBe('bad_season');
    expect(code(await set(2028, '2027-12-31', '2028-02-09'))).toBe('bad_season');
    expect(code(await set(2028, '2028-01-01', '2028-04-30'))).toBe('bad_season');
    expect((await gql(BASE, CLEAR_YEAR, { id: season(3), year: 2028 })).data.clearSeasonYear.years.map((y) => y.year)).toEqual([2026, 2027]);
    expect(code(await gql(BASE, CLEAR_YEAR, { id: season(3), year: 2028 }))).toBe('not_found');
  });
});
