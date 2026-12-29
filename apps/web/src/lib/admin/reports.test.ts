import { describe, expect, it } from 'vitest';
import { age, flagWords, groupReports, isPictureGroup, isScreenGroup, newestReport, nextKey, pictureWords, sizesOf, takesAlong } from './reports';

type Row = { id: string; createdAt: string; kind?: 'EMOTE' | 'PICTURE'; emote: { id: string } | null; picture?: { picture: { id: string } } | null };
const r = (id: string, emote: string | null, createdAt = '2026-11-20T10:00:00Z'): Row => ({ id, createdAt, emote: emote ? { id: emote } : null });

describe('report groups', () => {
  it('groups by emote with the most reported first, and keeps a deleted emote’s reports apart', () => {
    const g = groupReports([r('1', 'a'), r('2', 'b'), r('3', 'b'), r('4', null), r('5', null)]);
    expect(g.map((x) => [x.key, x.reports.length])).toEqual([['b', 2], ['a', 1], ['gone-4', 1], ['gone-5', 1]]);
  });

  it('groups an offline screen’s reports apart from an emote with the same id', () => {
    const s = (id: string, screen: string | null) => ({ id, createdAt: '2026-12-20T10:00:00Z', kind: 'OFFLINE_SCREEN' as const, emote: null, offlineScreen: screen ? { id: screen } : null });
    const g = groupReports([s('1', 'a'), s('2', 'a'), { ...s('3', null), kind: 'EMOTE' as const, emote: { id: 'a' } }, s('4', null)]);
    expect(g.map((x) => [x.key, x.reports.length, isScreenGroup(x)])).toEqual([['screen-a', 2, true], ['a', 1, false], ['gone-4', 1, true]]);
  });

  it('finds the newest report', () => {
    expect(newestReport([r('1', 'a', '2026-11-19T10:00:00Z'), r('2', 'a', '2026-11-20T10:00:00Z')])?.id).toBe('2');
    expect(newestReport([])).toBeUndefined();
  });

  it('says how old in a short form', () => {
    const now = Date.parse('2026-11-21T12:00:00Z');
    expect(age('2026-11-21T11:59:40Z', now)).toBe('now');
    expect(age('2026-11-21T11:30:00Z', now)).toBe('30m');
    expect(age('2026-11-21T09:00:00Z', now)).toBe('3h');
    expect(age('2026-11-19T12:00:00Z', now)).toBe('2d');
    expect(age('2026-10-01T12:00:00Z', now)).toMatch(/^2026\/10\/0[12]$/);
    expect(age('nope', now)).toBe('');
  });

  it('picks the row that took the place of a resolved one', () => {
    expect(nextKey(['a', 'b', 'c'], 1)).toBe('b');
    expect(nextKey(['a', 'b'], 5)).toBe('b');
    expect(nextKey([], 0)).toBeNull();
  });
});

describe('what a takedown takes along', () => {
  const mate = (id: string, owner: string | null) => ({ id, name: `e${id}`, state: 'APPROVED', deleted: false, owner: owner ? { id: owner, displayName: owner } : null });
  // Names stand in isolates, so a right-to-left one can't turn the sentence around.
  const said = (...mates: ReturnType<typeof mate>[]) => takesAlong(mates).replace(/[\u2068\u2069]/g, '');

  it('names up to three accounts, each once', () => {
    expect(said()).toBe('');
    expect(said(mate('1', 'nora'))).toBe('Also takes down 1 emote of another account made from the same file (nora).');
    expect(said(mate('1', 'nora'), mate('2', 'nora'), mate('3', 'kiwi'))).toBe('Also takes down 3 emotes of other accounts made from the same file (nora and kiwi).');
    expect(said(...['a', 'b', 'c', 'd', 'e'].map((o, i) => mate(String(i), o)))).toBe('Also takes down 5 emotes of other accounts made from the same file (a, b, c and 2 more).');
  });

  it('says the number is a least one when the list was cut, and leaves unknown owners out', () => {
    expect(said(...Array.from({ length: 50 }, (_, i) => mate(String(i), null)))).toBe('Also takes down 50 or more emotes of other accounts made from the same file.');
  });
});

describe('the inspector helpers', () => {
  const f = (name: string, scale: number, isStatic = false) => ({ name, scale, width: 32 * scale, height: 32 * scale, isStatic });
  it('lists one picture per scale, smallest first, without stills', () => {
    const e = { files: [f('2x.webp', 2), f('1x_static.webp', 1, true), f('1x.webp', 1), f('1x.avif', 1)] };
    expect(sizesOf(e).map((x) => x.name)).toEqual(['1x.webp', '2x.webp']);
  });
  it('words the flags', () => {
    expect(flagWords({ animated: true, flags: { zeroWidth: false, private: false, wide: false } })).toEqual(['Animated']);
    expect(flagWords({ animated: false, flags: { zeroWidth: false, private: false, wide: false } })).toEqual([]);
  });
});

describe('picture reports', () => {
  const p = (id: string, picture: string | null): Row => ({ id, createdAt: '2026-11-20T10:00:00Z', kind: 'PICTURE' as const, emote: null, picture: picture ? { picture: { id: picture } } : null });

  it('groups by the picture, so a report follows it when the account switches', () => {
    const g = groupReports([r('1', 'a'), p('2', 'x'), p('3', 'x'), p('4', null)]);
    expect(g.map((x) => [x.key, x.reports.length])).toEqual([['pic-x', 2], ['a', 1], ['gone-4', 1]]);
    expect(isPictureGroup(g[0])).toBe(true);
    expect(isPictureGroup({ reports: [{ kind: 'EMOTE' }] })).toBe(false);
    expect(isPictureGroup({ reports: [] })).toBe(false);
  });

  it('words the flags of a picture', () => {
    expect(pictureWords({ current: true, blocked: false, picture: { animated: true } })).toEqual(['Animated', 'Current picture']);
    expect(pictureWords({ current: false, blocked: true, picture: { animated: false } })).toEqual(['Switched away', 'File blocked']);
  });
});
