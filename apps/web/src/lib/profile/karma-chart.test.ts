import { describe, expect, it } from 'vitest';
import { KIND_LABEL, approvalsTo, kindLabel, points, signed, step, stepChart } from './karma-chart';
import { DEFAULT_RULES } from '$lib/standing/rules';

const box = { width: 400, height: 200, left: 40, right: 10, top: 10, bottom: 20 };
const day = (n: number) => new Date(Date.UTC(2027, 0, 1) + n * 86_400_000).toISOString();

describe('the standing chart', () => {
  it('draws steps from the first point to now, the threshold in range', () => {
    const c = stepChart([{ at: day(0), points: 0 }, { at: day(0), points: 1 }, { at: day(10), points: 3 }, { at: day(20), points: 3 }], 100, box);
    expect(c.line.startsWith('M40,')).toBe(true);
    // Only horizontal and vertical moves after the start: steps.
    expect(c.line.slice(c.line.indexOf('H'))).toMatch(/^([HV][\d.]+)+$/);
    expect(c.y(100)).toBeGreaterThanOrEqual(box.top);
    expect(c.y(100)).toBeLessThan(c.y(3));
    expect(c.x(Date.parse(day(20)))).toBe(390);
    // A dot per change: not the starting value, not "now".
    expect(c.dots).toHaveLength(2);
    expect(c.ticks).toContain(0);
    expect(c.ticks).toContain(100);
    expect(c.area.endsWith('Z')).toBe(true);
  });
  it('gives changes that are too close together one dot, where the last of them ends', () => {
    // 60 approvals in one hour, then one ten days later.
    const burst = Array.from({ length: 60 }, (_, i) => ({ at: new Date(Date.parse(day(10)) + i * 60_000).toISOString(), points: i + 1 }));
    const c = stepChart([{ at: day(0), points: 0 }, ...burst, { at: day(20), points: 63 }, { at: day(30), points: 63 }], 100, box);
    expect(c.dots.map((d) => [d.first, d.last, d.points])).toEqual([[0, 59, 60], [60, 60, 63]]);
    // The line still rises where the burst was.
    expect(c.line).toContain(`V${c.y(60)}`);
    // However dense the changes, dots never touch, and every change is in one.
    const daily = stepChart(Array.from({ length: 400 }, (_, i) => ({ at: day(i), points: i })), 100, box).dots;
    expect(daily.slice(1).every((d, i) => d.x - daily[i].x >= 12 && d.first === daily[i].last + 1)).toBe(true);
    expect([daily[0].first, daily.at(-1)!.last]).toEqual([0, 397]);
  });
  it('keeps negative points in view, and a single point gets 30 days of line', () => {
    const c = stepChart([{ at: day(0), points: 5 }, { at: day(5), points: -45 }, { at: day(6), points: -45 }], 100, box);
    expect(c.y(-45)).toBeLessThanOrEqual(box.height - box.bottom);
    expect(c.ticks).toContain(-45);
    const one = stepChart([{ at: day(40), points: 0 }], 100, box);
    expect(one.to - one.from).toBe(30 * 86_400_000);
    expect(one.dots).toHaveLength(0);
    expect(one.line).toMatch(/^M40,[\d.]+H390$/);
  });
});

describe('standing words', () => {
  it('counts approvals to the threshold at the current streak', () => {
    expect(step(10)).toBe(1);
    expect(step(11)).toBe(2);
    expect(step(21)).toBe(3);
    expect(approvalsTo(0, 5)).toBe(0);
    expect(approvalsTo(3, 0)).toBe(3);
    // From a streak of 20 every approval adds 3.
    expect(approvalsTo(36, 20)).toBe(12);
    // From 9: two at +1, then +2.
    expect(approvalsTo(4, 8)).toBe(3);
  });
  it('follows tuned standing rules (ADR 0070)', () => {
    const tuned = { ...DEFAULT_RULES, step1Points: 5, step1UpTo: 2, step2UpTo: 3 };
    expect([1, 2, 3, 4].map((s) => step(s, tuned))).toEqual([5, 5, 2, 3]);
    expect(approvalsTo(12, 0, tuned)).toBe(3);
    // Approvals that add nothing never get there.
    expect(approvalsTo(5, 0, { ...DEFAULT_RULES, step1Points: 0, step2Points: 0, step3Points: 0 })).toBeNull();
    expect(kindLabel('DECAY')).toBe('No uploads for 30 days');
    expect(kindLabel('DECAY', { ...DEFAULT_RULES, decayDays: 7 })).toBe('No uploads for 7 days');
    expect(kindLabel('APPROVED', tuned)).toBe(KIND_LABEL.APPROVED);
  });
  it('signs changes and says points', () => {
    expect(signed(3)).toBe('+3');
    expect(signed(-10)).toBe('-10');
    expect(signed(0)).toBe('0');
    expect(points(1)).toBe('1 point');
    expect(points(-1)).toBe('-1 point');
    expect(points(1200)).toBe('1.200 points');
  });
});
