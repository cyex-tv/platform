import { describe, expect, it } from 'vitest';
import {
  berlinClock, berlinDateTime, consequence, endsInText, fromBerlinInput, givenLine, holders, lastRun, monthEndBerlin, pillText, progressLine, replaceCandidate, rewardMessage, rewardName, rewardNote, runResult, stepLabel, toBerlinInput, lastDay, untilText,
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

describe('drop windows', () => {
  it('ends the month at Berlin midnight, across both clock changes', () => {
    // December: winter time (+1).
    expect(monthEndBerlin(Date.parse('2026-12-06T10:00:00Z'))).toBe('2026-12-31T23:00:00.000Z');
    // March: the clock goes forward on the 28th of 2027, so the end of March is summer time (+2).
    expect(monthEndBerlin(Date.parse('2027-03-10T12:00:00Z'))).toBe('2027-03-31T22:00:00.000Z');
    expect(monthEndBerlin(Date.parse('2027-03-31T21:59:00Z'))).toBe('2027-03-31T22:00:00.000Z');
    // October: it goes back on the 31st of 2027 (03:00 to 02:00), so the end of October is winter time (+1).
    expect(monthEndBerlin(Date.parse('2027-10-05T12:00:00Z'))).toBe('2027-10-31T23:00:00.000Z');
    expect(monthEndBerlin(Date.parse('2026-10-31T22:59:00Z'))).toBe('2026-10-31T23:00:00.000Z');
    // A moment past Berlin midnight belongs to the next month already.
    expect(monthEndBerlin(Date.parse('2026-10-31T23:00:00Z'))).toBe('2026-11-30T23:00:00.000Z');
  });
  it('says when a step ends', () => {
    const now = Date.parse('2026-12-06T10:00:00Z');
    expect(endsInText('2026-12-09T10:00:00Z', now)).toBe('Ends in 3 d');
    expect(endsInText('2026-12-06T15:00:00Z', now)).toBe('Ends in 5 h');
    expect(endsInText('2026-12-06T10:12:00Z', now)).toBe('Ends in 12 min');
    expect(endsInText('2026-12-06T10:00:00Z', now)).toBe('Ended');
    expect(endsInText('2026-12-01T10:00:00Z', now)).toBe('Ended');
  });
  it('labels the window in Berlin days', () => {
    expect(lastDay('2026-12-31T23:00:00Z')).toBe('2026/12/31');
    expect(lastDay('2026-06-30T22:00:00Z')).toBe('2026/06/30');
    expect(lastDay('2026-12-24T17:00:00Z')).toBe('2026/12/24 18:00');
    expect(lastDay(null)).toBeNull();
  });
  it('finds the step a new one would replace', () => {
    const start = Date.parse('2026-12-06T10:00:00Z');
    const dec = { id: 'D', minMonths: 1, state: 'LIVE', endsAt: '2026-12-31T23:00:00Z' };
    const nov = { id: 'N', minMonths: 1, state: 'ENDED', endsAt: '2026-11-30T23:00:00Z' };
    const open = { id: 'O', minMonths: 1, state: 'LIVE', endsAt: null };
    const draft = { id: 'X', minMonths: 1, state: 'DRAFT', endsAt: null };
    const other = { id: 'Y', minMonths: 6, state: 'LIVE', endsAt: null };
    expect(replaceCandidate([nov, dec, draft, other], 1, start)?.id).toBe('D');
    expect(replaceCandidate([nov, draft, other], 1, start)).toBeNull();
    // A step already over by the new start doesn't count; one with no end does and wins.
    expect(replaceCandidate([dec], 1, Date.parse('2027-01-01T00:00:00Z'))).toBeNull();
    expect(replaceCandidate([dec, open], 1, start)?.id).toBe('O');
    expect(replaceCandidate([dec], 1, start, 'D')).toBeNull();
    // Months planned ahead: February ends January's scheduled step, and a later one is never named.
    const jan = { id: 'J', minMonths: 1, state: 'SCHEDULED', launchAt: '2026-12-31T23:01:00Z', endsAt: null };
    expect(replaceCandidate([jan], 1, Date.parse('2027-01-31T23:01:00Z'))?.id).toBe('J');
    expect(replaceCandidate([jan], 1, start)).toBeNull();
    expect(rewardName({ note: ' December set ', minMonths: 1 })).toBe('December set');
    expect(rewardName({ note: null, minMonths: 6 })).toBe('6 months');
    expect(pillText({ state: 'ENDED', launchAt: null, launchedAt: '2026-12-01T00:00:00Z' })).toBe('Ended');
  });
});
