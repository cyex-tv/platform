import { describe, expect, it } from 'vitest';
import { cutByLimit } from './paste-limit';

const field = (value: string, maxLength: number, start = value.length, end = start) => ({ value, maxLength, selectionStart: start, selectionEnd: end });

describe('what a paste loses to a field’s limit', () => {
  it('is nothing when it fits or the field has no limit', () => {
    expect(cutByLimit(field('abc', 10), 'defg')).toBe(0);
    expect(cutByLimit(field('abc', 7), 'defg')).toBe(0);
    expect(cutByLimit(field('abc', -1), 'x'.repeat(500))).toBe(0);
    expect(cutByLimit(field('abc', 3), '')).toBe(0);
  });
  it('counts what does not fit after the text already there', () => {
    expect(cutByLimit(field('abc', 5), 'defg')).toBe(2);
    expect(cutByLimit(field('', 4), 'x'.repeat(10))).toBe(6);
    expect(cutByLimit(field('abcde', 5), 'x')).toBe(1);
  });
  it('lets a paste over a selection use the room the selection frees', () => {
    expect(cutByLimit(field('abcde', 5, 1, 4), 'xyz')).toBe(0);
    expect(cutByLimit(field('abcde', 5, 1, 4), 'wxyz')).toBe(1);
  });
});
