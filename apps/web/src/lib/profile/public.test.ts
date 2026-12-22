import { describe, expect, it } from 'vitest';
import { connectionUrl, inPlatformOrder, missingPlatforms } from './public';

describe('connectionUrl', () => {
  it('has no page for a Discord handle', () => {
    expect(connectionUrl('DISCORD', 'lumenfox')).toBeNull();
  });
  it('links Twitch and Kick logins, lowercase', () => {
    expect(connectionUrl('TWITCH', 'SomeOne_1')).toBe('https://www.twitch.tv/someone_1');
    expect(connectionUrl('KICK', 'Some-One')).toBe('https://kick.com/some-one');
  });
  it('refuses anything that is not a plain login', () => {
    for (const bad of ['', 'a/b', 'a b', '../x', 'x?y=1', 'x#', 'a'.repeat(65), 'né']) expect(connectionUrl('TWITCH', bad)).toBeNull();
  });
});

describe('platform order', () => {
  it('sorts Twitch, Kick, Discord, keeping the order within a platform', () => {
    const rows = [{ platform: 'DISCORD', n: 1 }, { platform: 'KICK', n: 2 }, { platform: 'TWITCH', n: 3 }, { platform: 'TWITCH', n: 4 }] as const;
    expect(inPlatformOrder(rows).map((r) => r.n)).toEqual([3, 4, 2, 1]);
    expect(rows[0].n).toBe(1); // the input is not changed
  });
  it('lists the platforms not linked yet, in order', () => {
    expect(missingPlatforms([])).toEqual(['TWITCH', 'KICK', 'DISCORD']);
    expect(missingPlatforms([{ platform: 'TWITCH' }, { platform: 'DISCORD' }])).toEqual(['KICK']);
    expect(missingPlatforms([{ platform: 'DISCORD' }])).toEqual(['TWITCH', 'KICK']);
    expect(missingPlatforms([{ platform: 'KICK' }, { platform: 'TWITCH' }, { platform: 'DISCORD' }])).toEqual([]);
  });
});
