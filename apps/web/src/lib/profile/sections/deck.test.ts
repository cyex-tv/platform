import { describe, expect, it } from 'vitest';
import { deckLabel, deckPicture, deckTitle, nothingToSet, plusLine } from './deck';

const plus = { active: false, status: 'none', shown: true, live: [] as { size: number; url: string }[] };

describe('cyex deck labels', () => {
  it('names badges like the deck', () => {
    expect(deckLabel({ id: 'founder', title: 'cyex founder', number: 37 })).toBe('Founder #37');
    expect(deckLabel({ id: 'spark', title: 'Spark', number: null })).toBe('Spark');
    expect(deckTitle({ id: 'founder', title: 'cyex founder', number: 37 })).toBe('cyex founder #37');
  });
  it('picks the smallest sharp picture, else the largest', () => {
    const imgs = [{ size: 72, url: 'c' }, { size: 18, url: 'a' }, { size: 36, url: 'b' }];
    expect(deckPicture(imgs, 18, 1)).toBe('a');
    expect(deckPicture(imgs, 18, 2)).toBe('b');
    expect(deckPicture(imgs, 28, 3)).toBe('c');
    expect(deckPicture([], 18, 1)).toBeNull();
  });
  it('has nothing to set only without badges and without Plus', () => {
    expect(nothingToSet({ badges: [], plus })).toBe(true);
    expect(nothingToSet({ badges: [], plus: { ...plus, active: true } })).toBe(false);
    expect(plusLine({ ...plus, active: true, status: 'approved', live: [{ size: 18, url: 'x' }] })).toBe('Active');
    expect(plusLine(plus)).toBe('Not active');
  });
});
