import { describe, expect, it } from 'vitest';
import { ApiError } from '$lib/api';
import * as F from './flow';

const src = (o: Partial<F.Source>): F.Source => ({
  provider: 'SEVEN_TV', name: '7TV', available: true, reason: null, message: null, importable: 0, alreadyImported: 0, note: null, runningJobId: null, ...o,
});
const em = (id: string, o: Partial<F.PreviewEmote> = {}): F.PreviewEmote => ({
  externalId: id, name: id, tags: [], animated: false, width: 32, height: 32, originListing: 'Listed', originPersonal: 'Approved',
  publicListing: 'APPROVED', personalUse: 'PENDING', personalReason: null, private: false, zeroWidth: false, notes: [], previewUrl: '', alreadyImported: false, emoteId: null, checked: true, ...o,
});

describe('the sign-up prompt', () => {
  const stv = src({ importable: 57 });
  const ffz = src({ provider: 'FFZ', name: 'FFZ', importable: 12 });
  const bttv = src({ provider: 'BTTV', name: 'BTTV', importable: 2 });
  it('shows when not seen and something is importable', () => {
    expect(F.shouldPrompt(false, [stv])).toBe(true);
  });
  it('never shows once seen', () => {
    expect(F.shouldPrompt(true, [stv, ffz])).toBe(false);
  });
  it('never shows with nothing importable (none found, all here already, unavailable)', () => {
    expect(F.shouldPrompt(false, [])).toBe(false);
    expect(F.shouldPrompt(false, [src({ importable: 0, alreadyImported: 9 })])).toBe(false);
    expect(F.shouldPrompt(false, [src({ available: false, importable: 4, reason: 'PROVIDER_UNAVAILABLE' })])).toBe(false);
  });
  it('names the counts per platform', () => {
    expect(F.promptText([stv, ffz])).toBe('We found 57 emotes you uploaded on 7TV and 12 on FFZ.');
    expect(F.promptText([stv, bttv, ffz])).toBe('We found 57 emotes you uploaded on 7TV, 2 on BTTV and 12 on FFZ.');
    expect(F.promptText([src({ importable: 1 })])).toBe('We found 1 emote you uploaded on 7TV.');
    expect(F.promptText([src({ importable: 1200 })])).toBe('We found 1.200 emotes you uploaded on 7TV.');
  });
});

describe('the platform choice', () => {
  it('offers only platforms with emotes to bring in', () => {
    const list = [src({ importable: 3 }), src({ provider: 'BTTV', name: 'BTTV', importable: 0 }), src({ provider: 'FFZ', name: 'FFZ', available: false, message: 'Link Twitch.' })];
    expect(F.offered(list).map((s) => s.provider)).toEqual(['SEVEN_TV']);
    expect(F.whyNot(list[2])).toBe('Link Twitch.');
    expect(F.whyNot(list[1])).toBe('No emotes you uploaded on BTTV were found.');
    expect(F.whyNot(src({ alreadyImported: 2 }))).toBe('Everything you uploaded on 7TV is here already (2 emotes).');
  });
});

describe('the picker’s filters', () => {
  const stv = [em('catJAM', { animated: true }), em('wide1', { width: 128, height: 32 }), em('mine', { private: true }), em('Old', { alreadyImported: true }), em('tall', { width: 32, height: 64 })];
  const bttv = [em('b1', { name: 'CATJAM' }), em('b2', { name: 'old' }), em('b3', { name: 'fresh' })];
  const names = F.clashNames([stv, bttv]);
  it('finds the names shared over the platforms, any case, the ones here included', () => {
    expect([...names].sort()).toEqual(['catjam', 'old']);
    expect(F.clashes(bttv[1], names)).toBe(true);
    expect(F.clashes(bttv[2], names)).toBe(false);
  });
  it('shows the right ones for each filter and the search', () => {
    const ids = (show: F.Show, q = '', picked = new Set<string>()) => stv.filter((e) => F.shown(e, show, picked.has(e.externalId), names, q)).map((e) => e.externalId);
    expect(ids('new')).toEqual(['catJAM', 'wide1', 'mine', 'tall']);
    expect(ids('all')).toHaveLength(5);
    expect(ids('animated')).toEqual(['catJAM']);
    expect(ids('wide')).toEqual(['wide1']);
    expect(ids('private')).toEqual(['mine']);
    expect(ids('clash')).toEqual(['catJAM', 'Old']);
    expect(ids('picked', '', new Set(['mine']))).toEqual(['mine']);
    expect(ids('all', 'CAT')).toEqual(['catJAM']);
    expect(F.isWide({ width: null, height: null })).toBe(false);
  });
  it('keep one of each name unpicks the later ones and the ones here already', () => {
    const out = F.extraNames([
      { provider: 'SEVEN_TV', emotes: stv, ids: ['catJAM', 'mine'] },
      { provider: 'BTTV', emotes: bttv, ids: ['b1', 'b2', 'b3'] },
    ]);
    expect(out).toEqual({ BTTV: ['b1', 'b2'] });
  });
  it('adds the platforms’ tallies up', () => {
    const t = F.addTallies([F.tally(stv, ['catJAM', 'mine']), F.tally(bttv, ['b1'])]);
    expect(t).toMatchObject({ total: 3, private: 1, personal: { PENDING: 3 } });
  });
});

describe('what a platform sends', () => {
  const list = [em('a'), em('b', { private: true, checked: false }), em('c', { alreadyImported: true, checked: false }), em('d', { personalUse: 'DENIED' })];
  it('Import all takes everything not imported before, private ones too', () => {
    expect(F.sending(list, { mode: 'all', ids: [] }, 1000)).toEqual(['a', 'b', 'd']);
    expect(F.defaults(list)).toEqual(F.selectable(list));
  });
  it('Customize takes the picks in preview order, never an imported one, up to the cap', () => {
    expect(F.sending(list, { mode: 'custom', ids: ['d', 'b', 'c'] }, 1000)).toEqual(['b', 'd']);
    expect(F.sending(list, { mode: 'custom', ids: ['d', 'b'] }, 1)).toEqual(['b']);
    expect(F.selectable(list)).toEqual(['a', 'b', 'd']);
  });
  it('the summary says the statuses', () => {
    const t = F.tally(list, ['a', 'b', 'd']);
    expect(t).toMatchObject({ total: 3, private: 1, listed: { APPROVED: 3, PENDING: 0, DENIED: 0 }, personal: { APPROVED: 0, PENDING: 2, DENIED: 1 } });
    expect(F.tallyLines(t)).toEqual(['Public listing: 3 listed right away.', 'Personal use: 2 waiting for review and 1 denied.', '1 comes in private, only for you.']);
    expect(F.tallyLines(F.tally(list, []))).toEqual([]);
  });
});

describe('errors', () => {
  it('each code has a title; the API’s message wins', () => {
    for (const code of ['import_no_account', 'import_not_linked', 'import_unavailable', 'import_running', 'too_many']) {
      const p = F.problem(new ApiError('', code));
      expect(p.code).toBe(code);
      expect(p.title.length).toBeGreaterThan(3);
      expect(p.text.length).toBeGreaterThan(10);
    }
    expect(F.problem(new ApiError('BTTV is down.', 'import_unavailable'))).toMatchObject({ text: 'BTTV is down.', retry: true });
    expect(F.problem(new ApiError('x', 'import_not_linked')).retry).toBe(false);
    expect(F.problem(new Error('boom')).code).toBe('network');
  });
  it('sizes', () => {
    expect(F.dims({ width: 112, height: 112 })).toBe('112 × 112 px');
    expect(F.dims({ width: null, height: null })).toBe('Size not given');
  });
});

describe('where the sign-up prompt may open', () => {
  it('never on the admin, the /me task pages or the sign-in pages', () => {
    for (const p of ['/admin', '/admin/review', '/me', '/me/settings', '/signin', '/authorize', '/restore']) expect(F.promptAllowedOn(p), p).toBe(false);
  });
  it('on the public pages and profiles', () => {
    for (const p of ['/', '/search', '/emotes/x', '/users/me', '/shop', '/menu', '/administrators']) expect(F.promptAllowedOn(p), p).toBe(true);
  });
});
