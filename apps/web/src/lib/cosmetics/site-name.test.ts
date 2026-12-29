import { beforeEach, describe, expect, it } from 'vitest';
import { badgeMatches, badgeName, cosmeticName, givenSiteName, setSiteNames, shortBadgeName } from './site-name.svelte';

beforeEach(() => setSiteNames([{ badgeId: 'B', siteName: 'First one' }]));

describe('shortBadgeName', () => {
  it('leaves out only a leading cyex.tv', () => {
    expect(shortBadgeName('cyex.tv Founder')).toBe('Founder');
    expect(shortBadgeName('cyex.tv Sub - 1 Year 3 Months')).toBe('Sub - 1 Year 3 Months');
    expect(shortBadgeName('Friend of cyex.tv')).toBe('Friend of cyex.tv');
    expect(shortBadgeName('cyex.tv')).toBe('cyex.tv');
    expect(shortBadgeName('cyex.tvish')).toBe('cyex.tvish');
  });
});

describe('badgeName', () => {
  it('is what staff wrote, else the name without the prefix', () => {
    expect(badgeName({ id: 'B', name: 'cyex.tv Founder' })).toBe('First one');
    expect(badgeName({ id: 'C', name: 'cyex.tv Helper' })).toBe('Helper');
    expect(badgeName({ name: 'cyex.tv Helper' })).toBe('Helper');
    expect(givenSiteName('B')).toBe('First one');
    expect(givenSiteName('C')).toBeNull();
  });

  it('leaves a paint its name', () => {
    expect(cosmeticName({ name: 'cyex.tv Glow', badge: null })).toBe('cyex.tv Glow');
    expect(cosmeticName({ name: 'cyex.tv Founder', badge: { id: 'C', name: 'cyex.tv Founder' } })).toBe('Founder');
  });

  it('is found by both names', () => {
    const b = { id: 'B', name: 'cyex.tv Founder' };
    for (const q of ['', 'first', 'FOUNDER', 'cyex.tv f']) expect(badgeMatches(b, q)).toBe(true);
    expect(badgeMatches(b, 'helper')).toBe(false);
  });
});
