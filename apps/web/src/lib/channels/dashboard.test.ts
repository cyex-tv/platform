import { describe, expect, it } from 'vitest';
import { slotsOpen, unlinkedPlatforms } from './dashboard';

describe('the capacity line', () => {
  it('says slots open in the cyex number format', () => {
    expect(slotsOpen(1_000_000, 31)).toBe('999.969 slots open');
    expect(slotsOpen(1000, 0)).toBe('1.000 slots open');
  });
  it('is singular for one, and never below zero', () => {
    expect(slotsOpen(10, 9)).toBe('1 slot open');
    expect(slotsOpen(10, 10)).toBe('0 slots open');
    expect(slotsOpen(10, 12)).toBe('0 slots open');
  });
});

describe('Add platform', () => {
  const ids = (linked: string[], discord: boolean) => unlinkedPlatforms(linked.map((platform) => ({ platform })), discord).map((p) => p.id);
  it('offers what is not linked, Twitch, Kick, Discord', () => {
    expect(ids(['TWITCH'], true)).toEqual(['KICK', 'DISCORD']);
    expect(ids(['KICK'], true)).toEqual(['TWITCH', 'DISCORD']);
  });
  it('offers Discord only once the server has it, and nothing when all are linked', () => {
    expect(ids(['TWITCH'], false)).toEqual(['KICK']);
    expect(ids(['TWITCH', 'KICK', 'DISCORD'], true)).toEqual([]);
  });
});
