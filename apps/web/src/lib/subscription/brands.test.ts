// @vitest-environment node
import { describe, expect, it } from 'vitest';
import { OUTLINES, runs, soften, type Point } from './brands';

describe('the logos’ outlines', () => {
  it('have no step too short to round the metal’s edge over (it tore the face open)', () => {
    for (const path of Object.values(OUTLINES)) {
      for (const run of runs(path, 1)) {
        const ends = run.map(({ at }) => at.slice(-2));
        for (let i = 1; i < ends.length; i++) expect(Math.hypot(ends[i][0] - ends[i - 1][0], ends[i][1] - ends[i - 1][1])).toBeGreaterThan(0.4);
      }
    }
  });

  it('have their openings: the X one, Discord two eyes, GitHub none (its cat is cut in from the edge)', () => {
    expect(runs(OUTLINES.x, 1)).toHaveLength(2);
    expect(runs(OUTLINES.discord, 1)).toHaveLength(3);
    expect(runs(OUTLINES.github, 1)).toHaveLength(1);
  });

  it('are whole steps, centred on the origin with y up', () => {
    for (const path of Object.values(OUTLINES)) {
      for (const run of runs(path, 1)) {
        expect(run[0].to).toBe('M');
        for (const { to, at } of run) {
          expect(at).toHaveLength(to === 'C' ? 6 : 2);
          for (const n of at) expect(Math.abs(n)).toBeLessThanOrEqual(12.5);
        }
      }
    }
    // GitHub's disc starts at its top.
    const [x, y] = runs(OUTLINES.github, 1)[0][0].at;
    expect(x).toBeCloseTo(0);
    expect(y).toBeGreaterThan(11);
  });
});

describe('soften', () => {
  const square: Point[] = [[0, 0], [10, 0], [10, 10], [0, 10], [0, 0]];
  const near = (line: Point[], x: number, y: number) => Math.min(...line.map((p) => Math.hypot(p[0] - x, p[1] - y)));

  it('takes every corner off a closed line, by no more than asked', () => {
    const round = soften(square, 1, true);
    for (const [x, y] of square) {
      expect(near(round, x, y)).toBeGreaterThan(0.2);
      expect(near(round, x, y)).toBeLessThan(1);
    }
    expect(round.every(([x, y]) => x >= 0 && x <= 10 && y >= 0 && y <= 10)).toBe(true);
  });

  it('keeps an open line’s ends, and leaves gentle bends alone', () => {
    const line: Point[] = [[0, 0], [5, 0], [5, 5]];
    const eased = soften(line, 1, false);
    expect(eased[0]).toEqual([0, 0]);
    expect(eased[eased.length - 1]).toEqual([5, 5]);
    expect(near(eased, 5, 0)).toBeGreaterThan(0.2);
    const bend: Point[] = [[0, 0], [5, 0], [10, 1]];
    expect(soften(bend, 1, false)).toEqual(bend);
  });
});
