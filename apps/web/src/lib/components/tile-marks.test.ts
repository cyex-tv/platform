import { describe, expect, it, vi } from 'vitest';

vi.mock('$env/dynamic/public', () => ({ env: {} }));
const { tileFlags } = await import('./EmoteTile.svelte');

const e = (over: Record<string, unknown> = {}) => ({ id: 'E', name: 'n', host: 'h', animated: false, files: [], owner: { id: 'me', displayName: 'Me' }, visibility: 'PUBLIC', ...over });
const keys = (over: Record<string, unknown>) => tileFlags(e(over)).map((f) => f.key);

describe('tile flags', () => {
  it('a public, plain emote has none', () => {
    expect(keys({})).toEqual([]);
    expect(keys({ flags: { zeroWidth: false, private: false }, approvals: { publicListing: 'APPROVED', personalUse: 'PENDING' } })).toEqual([]);
  });

  it('each flag on its own, for anyone’s emote', () => {
    expect(keys({ flags: { zeroWidth: true } })).toEqual(['zero-width']);
    expect(keys({ visibility: 'UNLISTED', owner: { id: 'other', displayName: 'O' } })).toEqual(['unlisted']);
    expect(keys({ visibility: 'PRIVATE' })).toEqual(['private']);
    expect(keys({ flags: { zeroWidth: false, private: true } })).toEqual(['private']);
    expect(keys({ approvals: { publicListing: 'APPROVED', personalUse: 'DENIED' } })).toEqual(['no-personal']);
  });

  it('they stack, in a fixed order; private wins over unlisted', () => {
    expect(keys({ flags: { zeroWidth: true, private: true }, visibility: 'UNLISTED', approvals: { personalUse: 'DENIED' } })).toEqual(['zero-width', 'private', 'no-personal']);
    expect(keys({ flags: { zeroWidth: true }, visibility: 'UNLISTED', approvals: { personalUse: 'DENIED' } })).toEqual(['zero-width', 'unlisted', 'no-personal']);
    for (const f of tileFlags(e({ flags: { zeroWidth: true }, visibility: 'UNLISTED' }))) expect(f.tip).toContain(f.label);
  });
});
