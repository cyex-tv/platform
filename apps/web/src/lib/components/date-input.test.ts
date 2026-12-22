import { describe, expect, it } from 'vitest';
import { addDays, addMonths, clampValue, dayAllowed, dayName, formatValue, monthGrid, parseTime, parseTyped, rangeMessage, splitValue, weekEnd, weekStart } from './date-input';

describe('formatValue', () => {
  it('writes the cyex format, 24-hour', () => {
    expect(formatValue('2026-12-22', 'date')).toBe('2026/12/22');
    expect(formatValue('2026-12-22T14:30', 'datetime')).toBe('2026/12/22 14:30');
    expect(formatValue('2026-12-22T14:30:59', 'datetime')).toBe('2026/12/22 14:30');
    expect(formatValue('2026-12-22T09:05', 'date')).toBe('2026/12/22');
    expect(formatValue('2026-12-22', 'datetime')).toBe('2026/12/22 00:00');
  });
  it('is empty for nothing or something that is not a day', () => {
    expect(formatValue('', 'date')).toBe('');
    expect(formatValue(null, 'date')).toBe('');
    expect(formatValue('2026-02-30', 'date')).toBe('');
    expect(formatValue('2026-12-22T25:00', 'datetime')).toBe('');
  });
});

describe('splitValue', () => {
  it('splits a day and a time', () => {
    expect(splitValue('2026-12-22T14:30')).toEqual({ day: '2026-12-22', time: '14:30' });
    expect(splitValue('2026-12-22')).toEqual({ day: '2026-12-22', time: '' });
    expect(splitValue('2026/12/22')).toBeNull();
  });
});

describe('parseTyped', () => {
  it('reads the three forms', () => {
    expect(parseTyped('2026/12/22', 'date')).toBe('2026-12-22');
    expect(parseTyped('2026-12-22', 'date')).toBe('2026-12-22');
    expect(parseTyped('22.12.2026', 'date')).toBe('2026-12-22');
    expect(parseTyped(' 2026/1/5 ', 'date')).toBe('2026-01-05');
    expect(parseTyped('5.1.2026', 'date')).toBe('2026-01-05');
  });
  it('reads an optional time, and keeps the old one when none is typed', () => {
    expect(parseTyped('2026/12/22 14:30', 'datetime')).toBe('2026-12-22T14:30');
    expect(parseTyped('22.12.2026 9:05', 'datetime')).toBe('2026-12-22T09:05');
    expect(parseTyped('2026-12-22T14:30', 'datetime')).toBe('2026-12-22T14:30');
    expect(parseTyped('2026-12-22T14:30:15', 'datetime')).toBe('2026-12-22T14:30');
    expect(parseTyped('2026/12/22', 'datetime', '18:45')).toBe('2026-12-22T18:45');
    expect(parseTyped('2026/12/22', 'datetime')).toBe('2026-12-22T00:00');
    expect(parseTyped('2026/12/22 14:30', 'date')).toBe('2026-12-22');
  });
  it('is empty for an empty field and null for what it cannot read', () => {
    expect(parseTyped('', 'date')).toBe('');
    expect(parseTyped('   ', 'datetime')).toBe('');
    expect(parseTyped('2026/02/30', 'date')).toBeNull();
    expect(parseTyped('2026/13/01', 'date')).toBeNull();
    expect(parseTyped('tomorrow', 'date')).toBeNull();
    expect(parseTyped('2026/12/22 24:00', 'datetime')).toBeNull();
    expect(parseTyped('2026/12/22 noon', 'datetime')).toBeNull();
    expect(parseTyped('12/22/2026', 'date')).toBeNull();
  });
  it('knows leap years', () => {
    expect(parseTyped('2028/02/29', 'date')).toBe('2028-02-29');
    expect(parseTyped('2100/02/29', 'date')).toBeNull();
    expect(parseTyped('2000/02/29', 'date')).toBe('2000-02-29');
  });
});

describe('parseTime', () => {
  it('reads HH:mm and close forms', () => {
    expect(parseTime('14:30')).toBe('14:30');
    expect(parseTime('9:05')).toBe('09:05');
    expect(parseTime('1430')).toBe('14:30');
    expect(parseTime('23:60')).toBeNull();
  });
});

describe('day arithmetic', () => {
  it('moves by days and months, kept inside the month', () => {
    expect(addDays('2026-12-31', 1)).toBe('2027-01-01');
    expect(addDays('2026-03-01', -1)).toBe('2026-02-28');
    expect(addDays('2026-03-29', 1)).toBe('2026-03-30'); // across the clock change
    expect(addMonths('2026-01-31', 1)).toBe('2026-02-28');
    expect(addMonths('2026-12-15', 1)).toBe('2027-01-15');
    expect(addMonths('2026-01-15', -13)).toBe('2024-12-15');
  });
  it('weeks start on Monday', () => {
    expect(weekStart('2026-12-22')).toBe('2026-12-21');
    expect(weekEnd('2026-12-22')).toBe('2026-12-27');
    expect(weekStart('2026-12-21')).toBe('2026-12-21');
    expect(weekEnd('2026-12-27')).toBe('2026-12-27');
  });
  it('the grid is six Monday-first weeks around the month', () => {
    const g = monthGrid(2026, 12);
    expect(g).toHaveLength(42);
    expect(g[0]).toBe('2026-11-30');
    expect(g[1]).toBe('2026-12-01');
    expect(g[41]).toBe('2027-01-10');
    expect(monthGrid(2026, 6)[0]).toBe('2026-06-01'); // a month that starts on a Monday
  });
  it('names a day for a screen reader', () => {
    expect(dayName('2026-12-22')).toBe('Tuesday 2026/12/22');
  });
});

describe('min and max', () => {
  it('allows the days inside them, by day for a datetime bound', () => {
    expect(dayAllowed('2026-12-22', '2026-12-22T18:00', '')).toBe(true);
    expect(dayAllowed('2026-12-21', '2026-12-22T18:00', '')).toBe(false);
    expect(dayAllowed('2026-12-31', '', '2026-12-30')).toBe(false);
    expect(dayAllowed('9999-12-31', '', '9999-12-31')).toBe(true);
  });
  it('says why a value is outside them, and pulls it in', () => {
    expect(rangeMessage('2026-12-22T17:00', 'datetime', '2026-12-22T18:00', '')).toBe('Pick 2026/12/22 18:00 or later.');
    expect(rangeMessage('2026-12-23', 'date', '', '2026-12-22')).toBe('Pick 2026/12/22 or earlier.');
    expect(rangeMessage('2026-12-22T18:00', 'datetime', '2026-12-22T18:00', '')).toBe('');
    expect(rangeMessage('', 'date', '2026-12-22', '')).toBe('');
    expect(clampValue('2026-12-22T17:00', 'datetime', '2026-12-22T18:00', '')).toBe('2026-12-22T18:00');
    expect(clampValue('2026-12-23T17:00', 'datetime', '2026-12-22T18:00', '')).toBe('2026-12-23T17:00');
  });
});
