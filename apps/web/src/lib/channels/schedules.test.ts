import { describe, expect, it } from 'vitest';
import { daysText, scheduleSentence, statusLine, whenText, type Schedule, type Schedules } from './schedules';

const Z = 'Europe/Berlin';
// Friday 2026-12-11 12:00 in Berlin.
const now = new Date('2026-12-11T11:00:00Z');

const night: Schedule = { id: 's1', setId: 'n', setName: 'Night', kind: 'WEEKLY', timeZone: Z, startsAt: null, endsAt: null, days: [1, 2, 3, 4, 5, 6, 7], startTime: '23:00', endTime: '07:00' };
const sub: Schedule = { id: 's2', setId: 'x', setName: 'Subathon', kind: 'ONCE', timeZone: Z, startsAt: '2026-12-18T17:00:00.000Z', endsAt: '2026-12-21T07:00:00.000Z', days: [], startTime: null, endTime: null };

describe('schedule sentences', () => {
  it('reads weekly and one-off schedules as one line', () => {
    expect(scheduleSentence(night, now, Z)).toBe('Night, every day 23:00–07:00');
    expect(scheduleSentence({ ...night, days: [1, 2, 3, 4, 5] }, now, Z)).toBe('Night, on weekdays 23:00–07:00');
    expect(scheduleSentence({ ...sub, startsAt: '2026-12-12T17:00:00.000Z', endsAt: '2026-12-14T07:00:00.000Z' }, now, Z)).toBe('Subathon, tomorrow 18:00 until Mon 08:00');
    expect(scheduleSentence(sub, now, Z)).toBe('Subathon, 2026/12/18 18:00 until 2026/12/21 08:00');
  });
  it('names the zone when it is not the viewer’s', () => {
    expect(scheduleSentence(night, now, 'America/New_York')).toBe('Night, every day 23:00–07:00 (Europe/Berlin time)');
  });
  it('days', () => {
    expect(daysText([6, 7])).toBe('on weekends');
    expect(daysText([5, 1, 3])).toBe('on Mon, Wed, Fri');
  });
  it('says when, close to now', () => {
    expect(whenText('2026-12-11T22:00:00Z', Z, now, true)).toBe('today at 23:00');
    expect(whenText('2026-12-12T06:00:00Z', Z, now, true)).toBe('tomorrow at 07:00');
    expect(whenText('2026-12-15T06:00:00Z', Z, now, true)).toBe('on Tue at 07:00');
    expect(whenText('2027-01-15T06:00:00Z', Z, now, true)).toBe('on 2027/01/15 at 07:00');
  });
});

describe('the Now line', () => {
  const base: Schedules = { schedules: [night], activeSetId: 'm', activeSetName: 'Main', runningId: null, returnSetId: null, next: { at: '2026-12-11T22:00:00.000Z', starts: true, setId: 'n', setName: 'Night' } };
  it('says what is active and what starts next', () => {
    expect(statusLine(base, now, Z)).toBe('Now: Main. Night starts today at 23:00.');
  });
  it('says when it goes back', () => {
    const running = { ...base, activeSetName: 'Night', runningId: 's1', next: { at: '2026-12-12T06:00:00.000Z', starts: false, setId: 'm', setName: 'Main' } };
    expect(statusLine(running, now, Z)).toBe('Now: Night. Back to Main tomorrow at 07:00.');
    expect(statusLine({ ...running, next: { ...running.next, setId: null, setName: null } }, now, Z)).toBe('Now: Night. Back to no set tomorrow at 07:00.');
  });
});
