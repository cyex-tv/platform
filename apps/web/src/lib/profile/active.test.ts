import { describe, expect, it } from 'vitest';
import { activeHref, channelsOf, pickChannel } from './active';

const profile = {
  identities: [
    { platform: 'KICK' as const, login: 'lumen' },
    { platform: 'TWITCH' as const, login: 'Lumen_Fox' },
  ],
  activeSets: [{ platform: 'TWITCH' as const, login: 'lumen_fox', setId: 'S1', setName: 'Main' }],
};

describe('a profile’s channels', () => {
  it('lists every linked channel, Twitch first, with the set it shows (logins ignore case)', () => {
    expect(channelsOf(profile)).toEqual([
      { platform: 'TWITCH', login: 'Lumen_Fox', set: { id: 'S1', name: 'Main' } },
      { platform: 'KICK', login: 'lumen', set: null },
    ]);
    expect(channelsOf(null)).toEqual([]);
  });

  it('keeps a set shown on a channel the identities don’t list', () => {
    expect(channelsOf({ identities: [], activeSets: profile.activeSets })).toEqual([{ platform: 'TWITCH', login: 'lumen_fox', set: { id: 'S1', name: 'Main' } }]);
  });

  it('?c= picks the channel, else the first', () => {
    const list = channelsOf(profile);
    expect(pickChannel(list, new URLSearchParams('c=kick'))?.platform).toBe('KICK');
    expect(pickChannel(list, new URLSearchParams('c=nope'))?.platform).toBe('TWITCH');
    expect(pickChannel([], new URLSearchParams())).toBeNull();
  });

  it('links the tab, with the channel for Kick', () => {
    expect(activeHref('a1')).toBe('/users/a1?s=active');
    expect(activeHref('a1', 'KICK')).toBe('/users/a1?s=active&c=kick');
  });
});
