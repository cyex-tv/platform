import { describe, expect, it, vi } from 'vitest';
vi.mock('$env/dynamic/public', () => ({ env: {} }));
import { ApiError } from '$lib/api';
import { seasonalHints, seasonalKey } from './keys';
import { ageText, approveBlock, approveLabel, belongs, scoreState, sectionOf, seasonalMessage, verdictOpen, waiting, type Link } from './links';
import { keyFrom, seasonProblems, validDay, validKey, windowText, yearProblem } from './seasons';

const person = (id: string) => ({ id, displayName: id, avatar: null });
const link = (o: Partial<Link> = {}): Link =>
  ({
    id: 'L1', state: 'PENDING', similarity: 88, needsSecond: false, nearIdentical: false, source: 'SUGGESTION', creator: person('maker'), firstReviewer: null, secondReviewer: null,
    decidedBy: null, pulledAt: null, openReports: 0, versionListed: true, fileChanged: false, served: false, version: { id: 'V', owner: person('owner') }, original: { id: 'O' },
    ...o,
  }) as unknown as Link;

describe('seasonal links', () => {
  it('reads the section from the address, Pending by default', () => {
    expect(sectionOf('reported')).toBe('reported');
    expect(sectionOf('nope')).toBe('pending');
    expect(sectionOf(null)).toBe('pending');
  });
  it('counts what waits', () => {
    expect(waiting({ pending: 2, secondApproval: 1, reported: 3 })).toBe(6);
    expect(waiting(null)).toBeUndefined();
  });
  it('labels the approval as one of two, then two of two, when the score is low', () => {
    expect(approveLabel(link())).toBe('Approve link');
    expect(approveLabel(link({ needsSecond: true }))).toBe('Approve link (1 of 2)');
    expect(approveLabel(link({ needsSecond: true, firstReviewer: person('nora') }))).toBe('Approve link (2 of 2)');
  });
  it('says why Approve is off', () => {
    expect(approveBlock(link(), 'me')).toBeNull();
    expect(approveBlock(link({ creator: person('me') }), 'me')).toMatch(/another moderator/);
    expect(approveBlock(link(), 'owner')).toMatch(/another moderator/);
    expect(approveBlock(link({ needsSecond: true, firstReviewer: person('me') }), 'me')).toMatch(/different moderator/);
    expect(approveBlock(link({ versionListed: false }), 'me')).toMatch(/isn’t listed/);
    expect(approveBlock(link({ fileChanged: true }), 'me')).toMatch(/picture changed/);
  });
  it('opens each verdict only where it applies', () => {
    expect(verdictOpen(link(), 'approve', 'me')).toBe(true);
    expect(verdictOpen(link(), 'keep', 'me')).toBe(false);
    expect(verdictOpen(link({ state: 'APPROVED', pulledAt: '2026-12-09T10:00:00Z', openReports: 1 }), 'keep', 'me')).toBe(true);
    expect(verdictOpen(link({ state: 'APPROVED', pulledAt: '2026-12-09T10:00:00Z' }), 'reject', 'me')).toBe(false);
    expect(verdictOpen(link({ state: 'REJECTED' }), 'reject', 'me')).toBe(false);
    expect(verdictOpen(link({ creator: person('me') }), 'reject', 'me')).toBe(false);
  });
  it('knows where a link belongs after a verdict', () => {
    expect(belongs(link(), 'pending')).toBe(true);
    expect(belongs(link({ firstReviewer: person('n') }), 'pending')).toBe(false);
    expect(belongs(link({ firstReviewer: person('n') }), 'second')).toBe(true);
    expect(belongs(link({ state: 'APPROVED' }), 'decided')).toBe(true);
    expect(belongs(link({ state: 'APPROVED', pulledAt: 'x' }), 'reported')).toBe(true);
    expect(belongs(link({ state: 'APPROVED' }), 'reported')).toBe(false);
  });
  it('words the score', () => {
    expect(scoreState(70)).toEqual({ label: 'Close match', low: false });
    expect(scoreState(69)).toEqual({ label: 'Low', low: true });
    expect(scoreState(null)).toEqual({ label: 'No score', low: true });
  });
  it('words an account’s age and marks it new under 14 days', () => {
    const now = Date.parse('2026-12-09T12:00:00Z');
    expect(ageText('2026-12-08T12:00:00Z', now)).toEqual({ text: '1 day', isNew: true });
    expect(ageText('2026-11-20T12:00:00Z', now)).toEqual({ text: '19 days', isNew: false });
    expect(ageText('2026-06-09T12:00:00Z', now).text).toBe('6 months');
    expect(ageText('2023-12-01T12:00:00Z', now).text).toBe('3 years');
  });
  it('turns the API’s refusals into short sentences', () => {
    expect(seasonalMessage(new ApiError('x', 'second_moderator_needed'))).toMatch(/different moderator/);
    expect(seasonalMessage(new ApiError('x', 'own_link'))).toMatch(/another moderator/);
    expect(seasonalMessage(new ApiError('x', 'version_not_listed'))).toMatch(/isn’t listed/);
    expect(seasonalMessage(new ApiError('x', 'version_file_changed'))).toMatch(/picture changed/);
    expect(seasonalMessage(new ApiError('Server words.', 'link_exists'))).toBe('Server words.');
  });
});

describe('seasonal keys', () => {
  it('maps J, K, A and R, and swaps A and R to keep and pull for reported links', () => {
    expect(seasonalKey('j', {}, false)).toEqual({ move: 1 });
    expect(seasonalKey('ArrowLeft', {}, false)).toEqual({ move: -1 });
    expect(seasonalKey('a', {}, false)).toEqual({ verdict: 'approve' });
    expect(seasonalKey('R', {}, false)).toEqual({ verdict: 'reject' });
    expect(seasonalKey('a', {}, true)).toEqual({ verdict: 'keep' });
    expect(seasonalKey('r', {}, true)).toEqual({ verdict: 'pull' });
    expect(seasonalKey('a', { ctrl: true }, false)).toBeNull();
    expect(seasonalKey('x', {}, false)).toBeNull();
  });
  it('hints only moving in Decided', () => {
    expect(seasonalHints(false, true).map((h) => h.keys)).toEqual(['J', 'K']);
    expect(seasonalHints(true, false)[0]).toEqual({ keys: 'A', label: 'Keep' });
  });
});

describe('seasons', () => {
  it('checks keys and days', () => {
    expect(validKey('lunar_new_year')).toBe(true);
    expect(validKey('1x')).toBe(false);
    expect(validKey('a')).toBe(false);
    expect(validDay('12-01')).toBe(true);
    expect(validDay('02-29')).toBe(false);
    expect(validDay('13-01')).toBe(false);
  });
  it('suggests a key from a name', () => {
    expect(keyFrom('Lunar New Year')).toBe('lunar_new_year');
    expect(keyFrom('Valentine’s Day!')).toBe('valentine_s_day');
    expect(keyFrom('2027 Fest')).toBe('fest');
  });
  it('reads the window', () => {
    expect(windowText({ defaultStart: '12-01', defaultEnd: '12-26', moving: false })).toBe('12/01 to 12/26');
    expect(windowText({ defaultStart: null, defaultEnd: null, moving: true })).toBe('Moving');
  });
  it('checks a year’s dates', () => {
    expect(yearProblem(2027, '2027-02-06', '2027-02-20')).toBeNull();
    expect(yearProblem(2027, '2026-12-30', '2027-01-02')).toMatch(/starts in 2027/);
    expect(yearProblem(2027, '2027-02-06', '2027-02-01')).toMatch(/on or after/);
    expect(yearProblem(2027, '2027-01-01', '2027-06-01')).toMatch(/93 days/);
  });
  it('lists the form’s problems', () => {
    expect(seasonProblems({ name: ' ', key: 'x', moving: false, start: '12-01', end: '' }, true)).toEqual({ name: expect.any(String), key: expect.any(String), days: expect.any(String) });
    expect(seasonProblems({ name: 'Pride', key: 'x', moving: true, start: '', end: '' }, false)).toEqual({ name: null, key: null, days: null });
  });
});
