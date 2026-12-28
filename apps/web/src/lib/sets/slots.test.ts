import { describe, expect, it } from 'vitest';
import { article, ARTICLES, summary } from '$lib/help/articles';
import { DEFAULT_SLOTS, fillSlots, monthsToMax, slotProblem, slotsAfter } from './slots';

const MORE = { base: 1500, step: 100, max: 3000 };

describe('emote slot settings', () => {
  it('checks each number against the API’s range', () => {
    expect(slotProblem('base', MORE)).toBeNull();
    expect(slotProblem('base', { ...MORE, base: 99 })).toBe('Starting slots must be between 100 and 10.000.');
    expect(slotProblem('step', { ...MORE, step: 0 })).toBe('Slots per month must be between 1 and 1.000.');
    expect(slotProblem('max', { ...MORE, max: 1499 })).toBe('The most must be between 1.500 and 10.000.');
    expect(slotProblem('max', { ...MORE, max: null })).toBe('Enter a whole number.');
  });
  it('counts what subscribed months give, as the API does', () => {
    expect([0, 1, 28, 29, 40].map((m) => slotsAfter(DEFAULT_SLOTS, m))).toEqual([1050, 1100, 2450, 2500, 2500]);
    expect(monthsToMax(DEFAULT_SLOTS)).toBe(29);
    expect(monthsToMax(MORE)).toBe(14);
    expect(slotsAfter(MORE, monthsToMax(MORE))).toBe(3000);
    expect(monthsToMax({ base: 1500, step: 100, max: 1500 })).toBe(0);
  });
  it('fills the help articles with the live numbers, and leaves none unfilled', () => {
    expect(fillSlots('{slots.base} +{slots.step} to {slots.max}', MORE)).toBe('1.500 +100 to 3.000');
    expect(summary(article('set-full')!, 400, MORE)).toContain('Channel sets hold up to 1.500 emotes. A subscription adds 100 slots right away and 100 more for each subscribed month, up to 3.000.');
    for (const a of ARTICLES) {
      expect(a.text, a.id).not.toContain('{slots');
      expect(summary(a, 5000), a.id).not.toMatch(/\{slots/);
    }
  });
});
