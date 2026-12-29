import { describe, expect, it } from 'vitest';
import { capacityLabel, capacityText, cloneError, cloneOutcome, fillPercent, filterMembers } from './public';

const m = (name: string, own: string) => ({ name, emote: { name: own } });

describe('filterMembers', () => {
  const items = [m('KEKW', 'KEKW'), m('laugh', 'KEKW'), m('Sadge', 'Sadge')];
  it('returns everything for an empty or blank search', () => {
    expect(filterMembers(items, '')).toHaveLength(3);
    expect(filterMembers(items, '   ')).toHaveLength(3);
  });
  it('matches the name in the set and the emote’s own name, ignoring case', () => {
    expect(filterMembers(items, 'kek').map((x) => x.name)).toEqual(['KEKW', 'laugh']);
    expect(filterMembers(items, 'LAUGH')).toHaveLength(1);
  });
  it('returns nothing when nothing matches', () => {
    expect(filterMembers(items, 'zzz')).toEqual([]);
  });
});

describe('capacity', () => {
  it('writes n / cap with dots', () => expect(capacityText(1234, 5000)).toBe('1.234 / 5.000'));
  it('says the same figure in words for a screen reader', () => {
    expect(capacityLabel(24, 1000)).toBe('24 of 1.000 emotes used');
    expect(capacityLabel(0, 250)).toBe('0 of 250 emotes used');
  });
  it('rounds the fill and clamps it', () => {
    expect(fillPercent(1, 3)).toBe(33);
    expect(fillPercent(2000, 1000)).toBe(100);
    expect(fillPercent(0, 1000)).toBe(0);
    expect(fillPercent(5, 0)).toBe(0);
  });
});

describe('cloneOutcome', () => {
  it('says what came along', () => {
    expect(cloneOutcome(1, 0)).toBe('1 emote copied.');
    expect(cloneOutcome(18, 0)).toBe('18 emotes copied.');
  });
  it('says how many were left out', () => expect(cloneOutcome(1200, 3)).toContain('3 left out'));
  it('names the one reason that fits, not all of them', () => {
    expect(cloneOutcome(1000, 20)).toContain('20 left out: the set is full.');
    expect(cloneOutcome(18, 2)).toBe('18 emotes copied. 2 left out: private or no longer available.');
    expect(cloneOutcome(18, 2)).not.toContain('size');
  });
});

describe('cloneError', () => {
  it('has words for the API codes', () => {
    expect(cloneError('rate_limited', '')).toContain('Try again');
    expect(cloneError('bad_name', '')).toContain('1 to 100');
    expect(cloneError('not_found', '')).toContain('deleted');
  });
  it('says why a set can’t be copied in the API’s own words', () => {
    // Staff took it off the listings, or the account has as many sets as it may have.
    const hidden = "Staff took this set off the listings, so it can't be copied.";
    expect(cloneError('forbidden', hidden)).toBe(hidden);
    const many = 'An account can have up to 100 channel sets. Delete one to make another.';
    expect(cloneError('limit_reached', many)).toBe(many);
  });
  it('falls back to the API’s own message', () => {
    expect(cloneError('weird', 'Server says no.')).toBe('Server says no.');
    expect(cloneError(undefined, '')).toBe('Couldn’t clone the set. Try again.');
  });
});
