import { describe, expect, it } from 'vitest';
import { DEFAULT_RULES, lowers, parseRule, ruleProblem, ruleProblems, stepBands, stepFor, summary } from './rules';

describe('standing rules', () => {
  it('reads boxes in cyex numbers', () => {
    expect(parseRule('1.000')).toBe(1000);
    expect(parseRule(' -50 ')).toBe(-50);
    expect(parseRule('')).toBeNull();
    expect(parseRule('1,5')).toBeNull();
    expect(parseRule('ten')).toBeNull();
  });

  it('checks the ranges the API checks, some hanging on other fields', () => {
    expect(ruleProblems(DEFAULT_RULES)).toEqual({});
    expect(ruleProblem('threshold', { ...DEFAULT_RULES, threshold: 0 })).toBe('Instant approval must be between 1 and 10.000.');
    expect(ruleProblem('floor', { ...DEFAULT_RULES, floor: -1001 })).toBe('Floor must be between -1.000 and 0.');
    expect(ruleProblem('decayFloor', { ...DEFAULT_RULES, threshold: 40, decayFloor: 40 })).toBe('Decay floor must be between -50 and 39.');
    expect(ruleProblem('removedPenalty', { ...DEFAULT_RULES, deniedPenalty: 20 })).toBe('Removed penalty must be between 20 and 1.000.');
    expect(ruleProblem('step2UpTo', { ...DEFAULT_RULES, step1UpTo: 30 })).toBe('Step 2 streak must be between 31 and 10.000.');
    expect(ruleProblem('decayDays', { ...DEFAULT_RULES, decayDays: null })).toBe('Enter a whole number.');
  });

  it('puts the defaults in the words the site used before', () => {
    expect(lowers(DEFAULT_RULES)).toBe('unlisted -3, removed -10, and -10 for every 30 days without an upload, down to 0');
    expect(stepBands(DEFAULT_RULES).map((b) => b.label)).toEqual(['1st to 10th in a row', '11th to 20th in a row', '21st in a row and on']);
    expect([1, 10, 11, 20, 21].map((s) => stepFor(DEFAULT_RULES, s))).toEqual([1, 1, 2, 2, 3]);
    expect(summary(DEFAULT_RULES)).toBe(
      'Uploads are approved at once from 100 points. Each approval adds 1 point for the first 10 in a row, 2 points for the next 10, then 3 points. An import adds 1 point, which doesn’t count towards that. A denial or unlisting takes 3 points, a removal 10 points, never below -50. Every 30 days without an upload or import takes 10 points, but time alone never goes below 0. Seasonal links need at least 0 points.',
    );
  });

  it('follows tuned numbers', () => {
    const r = { ...DEFAULT_RULES, step1UpTo: 1, step2UpTo: 2, decayPoints: 0, threshold: 1000 };
    expect(stepBands(r).map((b) => b.label)).toEqual(['1st in a row', '2nd in a row', '3rd in a row and on']);
    expect(lowers(r)).toBe('unlisted -3, removed -10');
    expect(summary(r)).toContain('from 1.000 points');
    expect(summary(r)).toContain('Time takes nothing.');
  });
});
