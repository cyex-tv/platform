import { describe, expect, it } from 'vitest';
import { pageCount, pageItems, readPage, rowsShown } from './pagination';

describe('pagination', () => {
  it('counts pages', () => {
    expect(pageCount(0, 100)).toBe(1);
    expect(pageCount(100, 100)).toBe(1);
    expect(pageCount(101, 100)).toBe(2);
    expect(pageCount(1234, 50)).toBe(25);
  });
  it('reads ?page= safely', () => {
    expect(readPage(null)).toBe(1);
    expect(readPage('abc')).toBe(1);
    expect(readPage('-3')).toBe(1);
    expect(readPage('7', 5)).toBe(5);
    expect(readPage('3', 5)).toBe(3);
  });
  it('shows first, last and the pages around the current one, with gaps', () => {
    expect(pageItems(1, 1)).toEqual([1]);
    expect(pageItems(1, 5)).toEqual([1, 2, 3, 4, 5]);
    expect(pageItems(4, 7)).toEqual([1, 2, 3, 4, 5, 6, 7]);
    expect(pageItems(1, 10)).toEqual([1, 2, 'gap', 10]);
    expect(pageItems(5, 10)).toEqual([1, 'gap', 4, 5, 6, 'gap', 10]);
    expect(pageItems(10, 10)).toEqual([1, 'gap', 9, 10]);
    expect(pageItems(3, 10)).toEqual([1, 2, 3, 4, 'gap', 10]);
    expect(pageItems(12, 10)).toEqual([1, 'gap', 9, 10]);
  });
  it('says which rows a page holds', () => {
    expect(rowsShown(1, 100, 1234)).toEqual([1, 100]);
    expect(rowsShown(13, 100, 1234)).toEqual([1201, 1234]);
    expect(rowsShown(1, 50, 0)).toEqual([0, 0]);
  });
});
