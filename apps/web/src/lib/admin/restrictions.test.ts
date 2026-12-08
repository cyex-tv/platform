import { describe, expect, it } from 'vitest';
import { HOLDS, holdOn, holdUntil, lengthWord, standing, timeLeft } from './restrictions';

const H = 3_600_000;

describe('timeLeft', () => {
  it('reads as days and hours, hours and minutes, or minutes', () => {
    expect(timeLeft(52 * H)).toBe('2d 4h');
    expect(timeLeft(48 * H)).toBe('2d');
    expect(timeLeft(3 * H + 20 * 60_000)).toBe('3h 20m');
    expect(timeLeft(5 * H)).toBe('5h');
    expect(timeLeft(12 * 60_000)).toBe('12m');
    expect(timeLeft(20_000)).toBe('under a minute');
  });
});

describe('lengthWord', () => {
  const at = '2026-11-01T10:00:00Z';
  it('names the span picked', () => {
    expect(lengthWord(at, '2026-11-08T10:00:00Z')).toBe('7 days');
    expect(lengthWord(at, '2026-11-02T10:00:00Z')).toBe('1 day');
    expect(lengthWord(at, '2026-11-01T11:00:00Z')).toBe('1 hour');
    expect(lengthWord(at, '2026-11-01T10:45:00Z')).toBe('45 minutes');
    expect(lengthWord(at, '2026-11-01T13:30:00Z')).toBe('3h 30m');
  });
  it('says permanent with no end', () => {
    expect(lengthWord(at, null)).toBe('permanent');
  });
});

describe('standing', () => {
  const now = Date.parse('2026-11-10T00:00:00Z');
  it('tells running, expired and lifted apart', () => {
    expect(standing({ active: true, endsAt: null }, now)).toBe('running');
    expect(standing({ active: true, endsAt: '2026-11-11T00:00:00Z' }, now)).toBe('running');
    expect(standing({ active: false, endsAt: '2026-11-09T00:00:00Z' }, now)).toBe('expired');
    expect(standing({ active: true, endsAt: '2026-11-09T00:00:00Z' }, now)).toBe('expired');
    expect(standing({ active: false, endsAt: null, liftedAt: '2026-11-05T00:00:00Z' }, now)).toBe('lifted');
  });
});

describe('the holds', () => {
  it('lists four kinds, bug reports with their own permission', () => {
    expect(HOLDS.map((h) => h.kind)).toEqual(['UPLOADS', 'TICKETS', 'BUG_REPORTS', 'ACCOUNT']);
    expect(HOLDS.find((h) => h.kind === 'BUG_REPORTS')).toMatchObject({ label: 'Bug reports', stopped: 'Bug reports restricted', hint: 'Can’t send bug reports.', permission: 'users.restrict_bug_reports' });
  });
  it('reads each kind’s flag and end from the account status', () => {
    const st = { uploadsBlocked: false, ticketsBlocked: false, bugReportsBlocked: true, bugReportsBlockedUntil: '2026-12-20T10:00:00Z', blocked: false };
    expect(HOLDS.filter((h) => holdOn(st, h.kind)).map((h) => h.kind)).toEqual(['BUG_REPORTS']);
    expect(holdUntil(st, 'BUG_REPORTS')).toBe('2026-12-20T10:00:00Z');
    expect(holdUntil(st, 'UPLOADS')).toBeUndefined();
    expect(holdOn({ uploadsBlocked: true, ticketsBlocked: false, blocked: false }, 'BUG_REPORTS')).toBe(false); // an old answer without the field
  });
});
