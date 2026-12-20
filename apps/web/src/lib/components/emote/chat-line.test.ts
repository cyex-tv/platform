import { describe, expect, it } from 'vitest';
import { applyEdit, CHAT_MAX, clampMessage, sameMessage, sanitize, splitDefault, textRoom } from './chat-line';
import { chatDefault } from './emote-page';

describe('splitDefault', () => {
  it('splits the default line at the name', () => {
    expect(splitDefault(chatDefault('fernYawn'), 'fernYawn')).toEqual({ before: 'run it back ', after: '' });
  });
  it('uses the final token when the name occurs in the sample text', () => {
    expect(splitDefault(chatDefault('back'), 'back')).toEqual({ before: 'run it back ', after: '' });
  });
  it('keeps everything before when the name is missing', () => {
    expect(splitDefault('hello', 'x')).toEqual({ before: 'hello', after: '' });
  });
});

describe('sanitize', () => {
  it('turns line breaks and no-break spaces into spaces and drops control characters', () => {
    expect(sanitize('a\r\nb\u00a0c\u0007d')).toBe('a b cd');
  });
  it('clamps to the room', () => {
    expect(sanitize('x'.repeat(300))).toHaveLength(CHAT_MAX);
    expect(sanitize('abcdef', 3)).toBe('abc');
    expect(sanitize('abc', -4)).toBe('');
  });
});

describe('clampMessage and room', () => {
  it('counts the name against the 200', () => {
    expect(textRoom('abcd')).toBe(196);
    const m = clampMessage({ before: 'a'.repeat(150), after: 'b'.repeat(150) }, 196);
    expect(m.before).toHaveLength(150);
    expect(m.after).toHaveLength(46);
  });
  it('compares messages', () => {
    expect(sameMessage({ before: 'a', after: 'b' }, { before: 'a', after: 'b' })).toBe(true);
    expect(sameMessage({ before: 'a', after: 'b' }, { before: 'a', after: 'c' })).toBe(false);
  });
});

describe('applyEdit', () => {
  const m = { before: 'hi ', after: ' bye' }; // positions: 0-2 text, 3 the emote, 4-7 text
  it('inserts text before and after the emote', () => {
    expect(applyEdit(m, 1, 1, 'X', 100)).toEqual({ message: { before: 'hXi ', after: ' bye' }, caret: 2 });
    expect(applyEdit(m, 5, 5, 'X', 100)).toEqual({ message: { before: 'hi ', after: ' Xbye' }, caret: 6 });
  });
  it('deletes text on one side', () => {
    expect(applyEdit(m, 0, 2, '', 100).message).toEqual({ before: ' ', after: ' bye' });
  });
  it('never deletes the emote when the range covers it', () => {
    expect(applyEdit(m, 0, 8, '', 100).message).toEqual({ before: '', after: '' });
    expect(applyEdit(m, 2, 5, 'Z', 100)).toEqual({ message: { before: 'hiZ', after: 'bye' }, caret: 3 });
    expect(applyEdit(m, 3, 4, '', 100).message).toEqual(m);
  });
  it('keeps pasted text to one line and within the room', () => {
    expect(applyEdit(m, 0, 0, 'a\nb', 100).message.before).toBe('a bhi ');
    const r = applyEdit(m, 0, 0, 'z'.repeat(50), 10);
    expect(r.message.before.length + r.message.after.length).toBeLessThanOrEqual(10);
  });
});
