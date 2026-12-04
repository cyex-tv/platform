import { describe, expect, it } from 'vitest';
import {
  berlinClock, berlinDateTime, consequence, fromBerlinInput, givenLine, holders, lastRun, pillText, progressLine, rewardMessage, rewardNote, runResult, stepLabel, toBerlinInput, untilText,
} from './subscriber-rewards';

describe('step labels', () => {
  it('names the steps', () => {
    expect(stepLabel(0)).toBe('Every subscriber');
    expect(stepLabel(1)).toBe('1 month');
    expect(stepLabel(1200)).toBe('1.200 months');
    expect(givenLine(0)).toBe('Given to every subscriber');
    expect(givenLine(6)).toBe('Given to subscribers from 6 months');
  });
  it('says which reward gave a grant', () => {
    expect(rewardNote({ rewardMonths: 6, months: 7 })).toBe('Given by the 6 months reward at 7 months');
    expect(rewardNote({ rewardMonths: 0, months: 1 })).toBe('Given by the every-subscriber reward at 1 month');
    expect(rewardNote({ rewardMonths: null })).toBeNull();
  });
});

describe('Europe/Berlin times', () => {
  it('turns a wall time into an instant across summer and winter time', () => {
    expect(fromBerlinInput('2026-12-24T12:00')).toBe('2026-12-24T11:00:00.000Z');
    expect(fromBerlinInput('2026-07-01T12:00')).toBe('2026-07-01T10:00:00.000Z');
    // The clock goes forward on the last Sunday of March and back on the last of October.
    expect(fromBerlinInput('2027-03-28T03:30')).toBe('2027-03-28T01:30:00.000Z');
    expect(fromBerlinInput('2026-10-25T01:30')).toBe('2026-10-24T23:30:00.000Z');
    expect(fromBerlinInput('nonsense')).toBeNull();
  });
  it('reads an instant back as wall time', () => {
    expect(toBerlinInput('2026-12-24T11:00:00.000Z')).toBe('2026-12-24T12:00');
    expect(toBerlinInput('2026-07-01T10:00:00.000Z')).toBe('2026-07-01T12:00');
    expect(berlinDateTime('2026-12-24T11:00:00.000Z')).toBe('2026/12/24 12:00');
    expect(berlinClock('2026-12-03T11:00:00.000Z')).toBe('12:00');
    expect(toBerlinInput(null)).toBe('');
  });
  it('says how long until a time', () => {
    const now = Date.parse('2026-12-03T08:48:00Z');
    expect(untilText('2026-12-03T12:00:00Z', now)).toBe('3 h 12 min');
    expect(untilText('2026-12-03T09:00:00Z', now)).toBe('12 min');
    expect(untilText('2026-12-03T08:48:10Z', now)).toBe('1 min');
    expect(untilText('2026-12-03T08:00:00Z', now)).toBe('under a minute');
  });
});

describe('the board', () => {
  it('words the state pill', () => {
    expect(pillText({ state: 'DRAFT', launchAt: null, launchedAt: null })).toBe('Draft');
    expect(pillText({ state: 'SCHEDULED', launchAt: '2026-12-24T11:00:00Z', launchedAt: null })).toBe('Launches 2026/12/24 12:00');
    expect(pillText({ state: 'LIVE', launchAt: null, launchedAt: '2026-12-03T10:00:00Z' })).toBe('Live since 2026/12/03');
  });
  it('words the last run', () => {
    expect(runResult({ state: 'DONE', given: 42, accounts: 31 })).toBe('gave 42 cosmetics to 31 accounts');
    expect(runResult({ state: 'DONE', given: 1, accounts: 1 })).toBe('gave 1 cosmetic to 1 account');
    expect(runResult({ state: 'DONE', given: 0, accounts: 0 })).toBe('nothing pending');
    expect(runResult({ state: 'FAILED', given: 0, accounts: 0 })).toBe('failed');
    const runs = [{ state: 'RUNNING', given: 0, accounts: 0, finishedAt: null, createdAt: 'a' }, { state: 'DONE', given: 1, accounts: 1, finishedAt: 'b', createdAt: 'b' }];
    expect(lastRun(runs)?.createdAt).toBe('b');
  });
  it('knows which step holds a cosmetic', () => {
    const rewards = [
      { id: 'R1', minMonths: 0, items: [{ kind: 'BADGE' as const, id: 'B1' }] },
      { id: 'R2', minMonths: 6, items: [{ kind: 'PAINT' as const, id: 'P1' }] },
    ];
    expect(holders(rewards).get('PAINT:P1')?.minMonths).toBe(6);
    expect(holders(rewards, 'R2').has('PAINT:P1')).toBe(false);
  });
});

describe('the dialog sentence', () => {
  const p = { accounts: 1234, cosmetics: 2 };
  it('says what saving does', () => {
    expect(consequence('NOW', false, p, false)).toBe('Gives 2 cosmetics to 1.234 subscribers at the next run');
    expect(consequence('AT', false, p, false)).toBe('Gives 2 cosmetics to 1.234 subscribers when it launches');
    expect(consequence('DRAFT', false, p, false)).toBe('Draft: gives nothing until launched');
    expect(consequence('NOW', false, null, false)).toBe('Gives – cosmetics to – subscribers at the next run');
    expect(consequence('DRAFT', true, p, false)).toBe('Gives 2 cosmetics to 1.234 subscribers at the next run');
    expect(consequence('NOW', false, null, true)).toBe('Pick at least one cosmetic.');
  });
});

describe('messages and the account line', () => {
  it('maps the API codes', () => {
    const e = Object.assign(new Error('raw'), { code: 'months_taken' });
    expect(rewardMessage(e)).toMatch(/step for that number of months/);
    expect(rewardMessage(Object.assign(new Error('Server said no.'), { code: 'other' }))).toBe('Server said no.');
    expect(rewardMessage('x')).toMatch(/Nothing was changed/);
  });
  it('writes the months line', () => {
    expect(progressLine({ months: 4, steps: [0, 1, 6], nextStep: 6 })).toBe('Subscribed for 4 months in total · next reward at 6 months');
    expect(progressLine({ months: 0, steps: [1], nextStep: 1 })).toBe('Subscribed for less than a month in total · next reward at 1 month');
    expect(progressLine({ months: 30, steps: [1], nextStep: null })).toBe('Subscribed for 30 months in total');
    expect(progressLine({ months: 3, steps: [], nextStep: null })).toBeNull();
  });
});
