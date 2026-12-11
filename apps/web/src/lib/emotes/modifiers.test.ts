import { describe, expect, it } from 'vitest';
import { MAX_PER_MESSAGE, MODIFIERS, parseToken, shows, tokenize } from './modifiers';

const codes = (t: string) => {
  const p = parseToken(t);
  return p && { base: p.base, codes: p.mods.map((m) => m.code) };
};

describe('parseToken', () => {
  it('splits a word into its base and known codes', () => {
    expect(codes('KEKW+w')).toEqual({ base: 'KEKW', codes: ['w'] });
    expect(codes('catJAM+f+rb+sm')).toEqual({ base: 'catJAM', codes: ['f', 'rb', 'sm'] });
  });
  it('leaves wrong words as plain text', () => {
    for (const t of ['KEKW', 'KEKW+', '+w', 'a++w', 'a+w+', 'KEKW+x', 'KEKW+W', 'KEKW+w+f+g+s', 'KE KW+w']) expect(codes(t), t).toBeNull();
  });
  it('counts a repeated code once', () => {
    expect(codes('KEKW+w+w+f')).toEqual({ base: 'KEKW', codes: ['w', 'f'] });
    expect(codes('KEKW+w+f+w+g')).toEqual({ base: 'KEKW', codes: ['w', 'f', 'g'] });
  });
  it('matches the API table: ten codes, three moving', () => {
    expect(MODIFIERS.map((m) => m.code)).toEqual(['w', 't', 'f', 'fv', 'sm', 'g', 'o', 's', 'sh', 'rb']);
    expect(MODIFIERS.filter((m) => m.moving).map((m) => m.code)).toEqual(['s', 'sh', 'rb']);
  });
});

describe('shows', () => {
  const spin = MODIFIERS.find((m) => m.code === 's')!;
  const wide = MODIFIERS.find((m) => m.code === 'w')!;
  it('follows the channel setting and reduced motion', () => {
    expect(shows(spin, 'ALL')).toBe(true);
    expect(shows(spin, 'ALL', true)).toBe(false);
    expect(shows(spin, 'STILL')).toBe(false);
    expect(shows(wide, 'STILL', true)).toBe(true);
    expect(shows(wide, 'OFF')).toBe(false);
  });
});

describe('tokenize', () => {
  const known: Record<string, string> = { KEKW: 'K', hat: 'H' };
  const find = (n: string) => known[n];
  const emotes = (text: string, opts = {}) =>
    tokenize(text, find, opts).flatMap((t) => (t.kind === 'emote' ? [{ name: t.name, codes: t.mods.map((m) => m.code), over: t.over.map((o) => o.name) }] : []));

  it('applies modifiers to known emotes only', () => {
    expect(emotes('KEKW+w nope+w')).toEqual([{ name: 'KEKW+w', codes: ['w'], over: [] }]);
    const text = tokenize('nope+w', find).map((t) => (t.kind === 'text' ? t.text : ''));
    expect(text).toEqual(['nope+w']);
  });
  it('drops what the setting leaves off; off keeps the word as text', () => {
    expect(emotes('KEKW+w+s', { mode: 'STILL' })).toEqual([{ name: 'KEKW+w+s', codes: ['w'], over: [] }]);
    expect(emotes('KEKW+s', { reducedMotion: true })).toEqual([{ name: 'KEKW+s', codes: [], over: [] }]);
    expect(emotes('KEKW+w', { mode: 'OFF' })).toEqual([]);
  });
  it('stacks Over on the emote before it, and is plain without one', () => {
    const t = tokenize('KEKW hat+o', find);
    expect(t).toHaveLength(1);
    expect(emotes('KEKW hat+o')).toEqual([{ name: 'KEKW', codes: [], over: ['hat+o'] }]);
    expect(emotes('hat+o KEKW')).toEqual([
      { name: 'hat+o', codes: [], over: [] },
      { name: 'KEKW', codes: [], over: [] },
    ]);
  });
  it(`shows at most ${MAX_PER_MESSAGE} modified emotes a message`, () => {
    const all = emotes(Array.from({ length: 10 }, () => 'KEKW+w').join(' '));
    expect(all.filter((e) => e.codes.length)).toHaveLength(MAX_PER_MESSAGE);
    expect(all).toHaveLength(10);
  });
});
