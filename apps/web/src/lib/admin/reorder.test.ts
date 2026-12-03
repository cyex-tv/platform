import { describe, expect, it } from 'vitest';
import { indexAt, moved, movedNote, target } from './reorder';

describe('reordering a list', () => {
  it('moves one entry and keeps the rest in order', () => {
    expect(moved(['a', 'b', 'c', 'd'], 0, 2)).toEqual(['b', 'c', 'a', 'd']);
    expect(moved(['a', 'b', 'c', 'd'], 3, 0)).toEqual(['d', 'a', 'b', 'c']);
    expect(moved(['a', 'b', 'c'], 1, 1)).toEqual(['a', 'b', 'c']);
  });
  it('clamps a move past either end and ignores an entry that is not there', () => {
    expect(moved(['a', 'b', 'c'], 0, 9)).toEqual(['b', 'c', 'a']);
    expect(moved(['a', 'b', 'c'], 2, -4)).toEqual(['c', 'a', 'b']);
    expect(moved(['a', 'b'], 5, 0)).toEqual(['a', 'b']);
    const list = ['a', 'b'];
    expect(moved(list, 0, 1)).not.toBe(list);
  });
  it('finds the row under the pointer, the first above the list and the last below it', () => {
    const rows = [0, 48, 96].map((top) => ({ top, height: 48 }));
    expect(indexAt(-20, rows)).toBe(0);
    expect(indexAt(10, rows)).toBe(0);
    expect(indexAt(48, rows)).toBe(1);
    expect(indexAt(143, rows)).toBe(2);
    expect(indexAt(900, rows)).toBe(2);
    expect(indexAt(5, [])).toBe(-1);
  });
  it('the menu moves one step or to an end, and offers nothing that changes nothing', () => {
    expect(target(1, 4, 'up')).toBe(0);
    expect(target(1, 4, 'down')).toBe(2);
    expect(target(1, 4, 'top')).toBe(0);
    expect(target(1, 4, 'bottom')).toBe(3);
    expect(target(0, 4, 'up')).toBeNull();
    expect(target(0, 4, 'top')).toBeNull();
    expect(target(3, 4, 'down')).toBeNull();
    expect(target(3, 4, 'bottom')).toBeNull();
    expect(target(0, 1, 'down')).toBeNull();
  });
  it('says where it went', () => {
    expect(movedNote('Not an emote', 0, 7)).toBe('Not an emote moved to 1 of 7.');
  });
});
