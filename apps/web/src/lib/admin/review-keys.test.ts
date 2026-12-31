import { describe, expect, it } from 'vitest';
import { keyHints, moveOfKey, reasonOfKey, REVIEW_KEYS } from './review-keys';

describe('the review queue keys', () => {
  it('N and J go to the next upload, K to the previous one', () => {
    expect(moveOfKey('n')).toBe(1);
    expect(moveOfKey('N')).toBe(1);
    expect(moveOfKey('j')).toBe(1);
    expect(moveOfKey('k')).toBe(-1);
    expect(moveOfKey('a')).toBeNull();
  });
  it('never with a modifier held, so browser and system shortcuts keep working', () => {
    for (const mods of [{ ctrl: true }, { meta: true }, { alt: true }, { shift: true }]) expect(moveOfKey('n', mods)).toBeNull();
  });
  it('a digit is the ready reason at that place, and nothing past the list', () => {
    const presets = ['Blurry', 'Duplicate', 'Not an emote'];
    expect(reasonOfKey('1', presets)).toBe('Blurry');
    expect(reasonOfKey('3', presets)).toBe('Not an emote');
    expect(reasonOfKey('4', presets)).toBeNull();
    expect(reasonOfKey('0', presets)).toBeNull();
    expect(reasonOfKey('a', presets)).toBeNull();
    expect(reasonOfKey('12', presets)).toBeNull();
  });
  it('the line under the toolbar names the keys for the queue at hand', () => {
    expect(keyHints('main', false, 7).map((h) => `${h.keys} ${h.label}`)).toEqual(['A Approve', 'B Approve both', 'D Deny listing', '1-7 Reason', 'N Next', 'U Undo']);
    expect(keyHints('personal', false, 1).map((h) => `${h.keys} ${h.label}`)).toEqual(['A Approve', 'D Deny', '1 Reason', 'N Next', 'U Undo']);
    expect(keyHints('main', false, 0).map((h) => h.keys)).toEqual(['A', 'B', 'D', 'N', 'U']);
    expect(keyHints('main', false, 12).find((h) => h.label === 'Reason')?.keys).toBe('1-9');
    expect(keyHints('main', true, 7).map((h) => h.keys)).toEqual(['N', 'K', 'Enter']);
  });
  it('the shortcut sheet says the same', () => {
    const text = REVIEW_KEYS.items.map((i) => `${i.keys.join('/')}: ${i.label}`).join(' | ');
    expect(text).toContain('N/J: Next upload');
    expect(text).toContain('Shift+P: Deny personal use');
    expect(text).not.toContain('| N: Deny');
  });
});
