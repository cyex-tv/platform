import { describe, expect, it } from 'vitest';
import { clampIndex, columnsFrom, isNavKey, nextIndex } from './grid-nav';

describe('columnsFrom', () => {
  it('counts the tiles on the first row', () => {
    expect(columnsFrom([10, 10, 10, 10, 180, 180, 180])).toBe(4);
    expect(columnsFrom([10, 11, 9, 180])).toBe(3);
  });
  it('is at least 1', () => {
    expect(columnsFrom([])).toBe(1);
    expect(columnsFrom([10, 200, 400])).toBe(1);
  });
});

describe('nextIndex (10 tiles, 4 columns: rows of 4, 4 and 2)', () => {
  const go = (key: Parameters<typeof nextIndex>[0], i: number) => nextIndex(key, i, 10, 4);
  it('walks the reading order and stops at the ends', () => {
    expect(go('ArrowRight', 3)).toBe(4);
    expect(go('ArrowLeft', 4)).toBe(3);
    expect(go('ArrowLeft', 0)).toBe(0);
    expect(go('ArrowRight', 9)).toBe(9);
  });
  it('keeps the column going up and down and stops at the first and last row', () => {
    expect(go('ArrowDown', 1)).toBe(5);
    expect(go('ArrowUp', 5)).toBe(1);
    expect(go('ArrowUp', 2)).toBe(2);
    expect(go('ArrowDown', 9)).toBe(9);
  });
  it('lands on the last tile when the row below is short', () => {
    expect(go('ArrowDown', 6)).toBe(9);
    expect(go('ArrowDown', 7)).toBe(9);
  });
  it('Home and End', () => {
    expect(go('Home', 6)).toBe(0);
    expect(go('End', 2)).toBe(9);
  });
  it('one column behaves as a list, one row as a strip', () => {
    expect(nextIndex('ArrowDown', 2, 5, 1)).toBe(3);
    expect(nextIndex('ArrowUp', 0, 5, 1)).toBe(0);
    expect(nextIndex('ArrowDown', 1, 3, 5)).toBe(1);
  });
  it('nothing to move in', () => {
    expect(nextIndex('ArrowRight', 0, 0, 4)).toBe(-1);
  });
});

describe('helpers', () => {
  it('knows the navigation keys', () => {
    expect(isNavKey('Home')).toBe(true);
    expect(isNavKey('Enter')).toBe(false);
  });
  it('keeps the tab stop inside the list', () => {
    expect(clampIndex(9, 4)).toBe(3);
    expect(clampIndex(-1, 4)).toBe(0);
    expect(clampIndex(2, 0)).toBe(0);
  });
});
