import { describe, expect, it } from 'vitest';
import { pickSized } from '$lib/cosmetics/badgeFile';
import { deckBadge, deckLabel, deckTitle, plusLine } from './deck';

const plus = { active: false, status: 'none', shown: true, live: [] as { size: number; url: string }[] };

describe('cyex deck labels', () => {
  it('names badges like the deck', () => {
    expect(deckLabel({ id: 'founder', title: 'cyex founder', number: 37 })).toBe('Founder #37');
    expect(deckLabel({ id: 'spark', title: 'Spark', number: null })).toBe('Spark');
    expect(deckTitle({ id: 'founder', title: 'cyex founder', number: 37 })).toBe('cyex founder #37');
  });
  it('is a badge the tiles and previews can draw', () => {
    const images = [{ size: 72, url: 'c' }, { size: 18, url: 'a' }, { size: 36, url: 'b' }];
    const b = deckBadge({ id: 'founder', title: 'cyex founder', number: 37, images, animatedImages: [] });
    expect([b.id, b.name, b.tooltip, b.image.animated]).toEqual(['founder', 'Founder #37', 'cyex founder #37', false]);
    expect(b.image.sized).toBe(images);
  });
  it('picks the smallest sharp picture, else the largest', () => {
    const imgs = [{ size: 72, url: 'c' }, { size: 18, url: 'a' }, { size: 36, url: 'b' }];
    expect(pickSized(imgs, 18, 1)).toBe('a');
    expect(pickSized(imgs, 18, 2)).toBe('b');
    expect(pickSized(imgs, 48, 3)).toBe('c');
    expect(pickSized([], 18, 1)).toBeNull();
  });
  it('says where cyex Plus stands', () => {
    expect(plusLine({ ...plus, active: true, status: 'approved', live: [{ size: 18, url: 'x' }] })).toBe('Active');
    expect(plusLine(plus)).toBe('Not active');
  });
});
