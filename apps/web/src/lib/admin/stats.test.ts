import { describe, expect, it } from 'vitest';
import { addDays, average, axis, cohortRows, durationText, percentText, ratio, bucketSize, buckets, change, changeText, dayText, last, money, parseRange, reduce, sum } from './stats';

const rows = [
  { day: '2026-12-13', n: 2, total: 10, seen: 0 },
  { day: '2026-12-14', n: 3, total: 13, seen: 40 },
  { day: '2026-12-15', n: 5, total: 18, seen: 60 },
];

describe('statistics helpers', () => {
  it('reads the range from the address, 30 days otherwise', () => {
    expect(parseRange('7')).toBe('7');
    expect(parseRange('0')).toBe('0');
    expect(parseRange('12')).toBe('30');
    expect(parseRange(null)).toBe('30');
  });

  it('sums flows, takes totals at the end and averages only counted days', () => {
    expect(sum(rows, 'n')).toBe(10);
    expect(last(rows, 'total')).toBe(18);
    expect(last([], 'total')).toBe(0);
    expect(average(rows, 'seen', '2026-12-14')).toBe(50);
    expect(average(rows, 'seen', null)).toBeNull();
    expect(average(rows, 'seen', '2027-01-01')).toBeNull();
  });

  it('says the change against the period before, or nothing to compare with', () => {
    expect(change(112, 100)).toBeCloseTo(12);
    expect(change(5, 0)).toBeNull();
    expect(change(null, 3)).toBeNull();
    expect(changeText(12.4)).toBe('+12%');
    expect(changeText(-3.6)).toBe('-4%');
    expect(changeText(0.3)).toBe('0%');
    expect(changeText(1499.6)).toBe('+1.500%');
  });

  it('groups by day, week and month as the range grows', () => {
    expect(bucketSize(90)).toBe('day');
    expect(bucketSize(365)).toBe('week');
    expect(bucketSize(1200)).toBe('month');
    expect(buckets(rows, 'day').map((b) => b.label)).toEqual(['2026/12/13', '2026/12/14', '2026/12/15']);
    // 2026-12-13 is a Sunday: the 14th starts a new week.
    const weeks = buckets(rows, 'week');
    expect(weeks.map((b) => b.rows.length)).toEqual([1, 2]);
    expect(weeks[1].label).toBe('Week of 2026/12/14');
    expect(buckets(rows, 'month')).toHaveLength(1);
    expect(reduce(weeks[1], 'n', 'sum')).toBe(8);
    expect(reduce(weeks[1], 'total', 'last')).toBe(18);
    expect(reduce(weeks[1], 'seen', 'mean', '2026-12-14')).toBe(50);
    expect(reduce(weeks[0], 'seen', 'mean', '2026-12-14')).toBeNull();
  });

  it('rounds an axis to clean steps', () => {
    expect(axis(0)).toEqual([0, 1]);
    expect(axis(9)).toEqual([0, 5, 10]);
    expect(axis(290)).toEqual([0, 100, 200, 300]);
    expect(axis(1234)).toEqual([0, 500, 1000, 1500]);
    expect(axis(48000, 41000)).toEqual([40000, 42500, 45000, 47500, 50000]);
    expect(axis(5, 5)).toEqual([0, 2, 4, 6]);
  });

  it('writes days and money the cyex way', () => {
    expect(dayText('2026-12-14')).toBe('2026/12/14');
    expect(money(123456, 'EUR')).toBe('1.234,56 EUR');
    expect(money(5, 'USD')).toBe('0,05 USD');
  });
});

describe('the extra statistics helpers', () => {
  it('reads a daily peak as the highest of the days', () => {
    const b = buckets(rows, 'month')[0];
    expect(reduce(b, 'seen', 'max')).toBe(60);
    expect(reduce({ label: '', rows: [] }, 'seen', 'max')).toBeNull();
  });

  it('writes shares, durations and day sums the cyex way', () => {
    expect(percentText(0.314)).toBe('31%');
    expect(percentText(null)).toBe('–');
    expect(ratio(1, 4)).toBe(0.25);
    expect(ratio(1, 0)).toBeNull();
    expect(durationText(45)).toBe('45 min');
    expect(durationText(210)).toBe('3,5 h');
    expect(durationText(60 * 24 * 3)).toBe('3 days');
    expect(durationText(0)).toBe('–');
    expect(addDays('2026-12-30', 3)).toBe('2027-01-02');
  });

  it('groups the funnel by week and only counts returns whose window is over', () => {
    const day = (d: string, size: number, back7: number, back30: number) => ({
      day: d, cohortSize: size, cohortLinked: size - 1, cohortEmoted: 1, cohortBack7: back7, cohortBack30: back30,
    });
    // Mon 2026-11-30 week: two old days; the next week: a day too young for the 30-day window.
    const days = [day('2026-11-30', 10, 4, 6), day('2026-12-01', 10, 2, 4), day('2026-12-14', 8, 0, 0)];
    const [first, second] = cohortRows(days, 'day', '2026-12-16', '2026-11-01');
    expect(first).toMatchObject({ size: 20, linked: 18, emoted: 2, back7: 0.3 });
    // Both days are 15 days old at most: past 7, not yet past 30.
    expect(first.back30).toBeNull();
    // A day made 2 days ago has had neither window.
    expect(second).toMatchObject({ size: 8, back7: null, back30: null });
    // Before returns were noticed there is nothing to say.
    expect(cohortRows(days, 'day', '2026-12-16', '2026-12-10')[0].back7).toBeNull();
  });
});
