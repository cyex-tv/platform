import { describe, expect, it } from 'vitest';
import { ApiError } from '$lib/api';
import { defaultWindow, goalLabel, goalMessage, goalPhrase, progressText } from './gift-goals';

describe('gift goals', () => {
  it('names a goal by its gifts', () => {
    expect(goalLabel(1)).toBe('1 gift');
    expect(goalLabel(12)).toBe('12 gifts');
    expect(goalLabel(1200)).toBe('1.200 gifts');
    expect(goalPhrase(10)).toBe('the 10 gifts goal');
  });

  it('starts the counting window from the event’s claim window', () => {
    const w = defaultWindow('2026-12-01T00:00:00Z', '2026-12-20T00:00:00Z');
    expect(w.from.toISOString()).toBe('2026-12-01T00:00:00.000Z');
    expect(w.until.toISOString()).toBe('2026-12-20T00:00:00.000Z');
  });

  it('falls back to 30 days when the claim window is open ended or backwards', () => {
    const now = new Date('2026-12-05T10:00:00Z');
    expect(defaultWindow(null, null, now).until.toISOString()).toBe('2027-01-04T10:00:00.000Z');
    const open = defaultWindow('2026-12-01T00:00:00Z', null, now);
    expect(open.until.toISOString()).toBe('2026-12-31T00:00:00.000Z');
    const back = defaultWindow('2026-12-10T00:00:00Z', '2026-12-01T00:00:00Z', now);
    expect(back.until.getTime()).toBeGreaterThan(back.from.getTime());
  });

  it('says what an error code means', () => {
    expect(goalMessage(new ApiError('x', 'goal_taken'))).toContain('for that many gifts');
    expect(goalMessage(new ApiError('Their words', 'something_else'))).toBe('Their words');
    expect(goalMessage(new Error('boom'))).toContain('Nothing was changed');
  });

  it('writes progress without passing the goal', () => {
    expect(progressText(7, 10)).toBe('7 of 10 gifted');
    expect(progressText(14, 12)).toBe('12 of 12 gifted');
  });
});
