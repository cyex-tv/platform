import { describe, expect, it } from 'vitest';
import { avifFailed, pictureFor, stillAvif, type Picture } from './emote';

const file = (name: string, width = 32) => ({ name, width, height: 32, isStatic: name.includes('_static') });
const still: Picture = {
  host: 'h',
  animated: false,
  files: [1, 2, 3, 4].flatMap((k) => [file(`${k}x.webp`, 32 * k), ...(k === 3 ? [] : [file(`${k}x.avif`, 32 * k)])]),
};
const moving: Picture = {
  host: 'h',
  animated: true,
  files: [1, 2, 4].flatMap((k) => [file(`${k}x.webp`, 32 * k), file(`${k}x_static.webp`, 32 * k), file(`${k}x_static.avif`, 32 * k), file(`${k}x.avif`, 32 * k)]),
};

describe('stillAvif', () => {
  it('takes the AVIF twin of a still when supported and listed', () => {
    expect(stillAvif(still, 'h/2x.webp', true)).toBe('h/2x.avif');
  });
  it('stays WebP when not supported', () => {
    expect(stillAvif(still, 'h/2x.webp', false)).toBe('h/2x.webp');
  });
  it('stays WebP where no AVIF is listed for that size', () => {
    expect(stillAvif(still, 'h/3x.webp', true)).toBe('h/3x.webp');
  });
  it('never swaps a moving file, even if an animated AVIF is listed', () => {
    expect(stillAvif(moving, 'h/2x.webp', true)).toBe('h/2x.webp');
  });
  it('takes the still first frame of an animated emote', () => {
    expect(stillAvif(moving, 'h/2x_static.webp', true)).toBe('h/2x_static.avif');
  });
  it('leaves foreign hosts and non-WebP urls alone', () => {
    expect(stillAvif(still, 'other/2x.webp', true)).toBe('other/2x.webp');
    expect(stillAvif(still, 'h/2x.png', true)).toBe('h/2x.png');
  });
});

describe('pictureFor with AVIF', () => {
  it('is exactly the old answer when AVIF is off', () => {
    expect(pictureFor(still, 2)).toEqual({ src: 'h/2x.webp', srcset: undefined, fallback: undefined });
  });
  it('picks the AVIF once the file is picked in script', () => {
    expect(pictureFor(still, 2, false, undefined, true)).toEqual({ src: 'h/2x.avif', srcset: undefined, fallback: 'h/2x.webp' });
    expect(pictureFor(still, 1, false, 28, true).src).toBe('h/1x.avif');
  });
  it('keeps the server render and hydration on the WebP srcset', () => {
    const p = pictureFor(still, 0, false, undefined, true);
    expect(p.src).toBe('h/1x.webp');
    expect(p.srcset).toContain('h/2x.webp 2x');
    expect(p.fallback).toBeUndefined();
  });
  it('moving emotes stay WebP, frozen ones take the still AVIF', () => {
    expect(pictureFor(moving, 2, false, undefined, true).src).toBe('h/2x.webp');
    expect(pictureFor(moving, 2, true, undefined, true).src).toBe('h/2x_static.avif');
  });
});

describe('avifFailed', () => {
  const img = (src: string) => {
    const el = { src, getAttribute: () => el.src } as unknown as HTMLImageElement;
    return el;
  };
  it('falls back once to the WebP, then does nothing', () => {
    const el = img('h/2x.avif');
    let sets = 0;
    const proxy = new Proxy(el, {
      set(t, k, v) {
        if (k === 'src') sets++;
        (t as unknown as Record<string, unknown>)[k as string] = v;
        return true;
      },
    });
    const ev = { currentTarget: proxy } as unknown as Event;
    avifFailed(ev, 'h/2x.webp');
    expect(el.src).toBe('h/2x.webp');
    avifFailed(ev, 'h/2x.webp');
    avifFailed(ev, 'h/2x.webp');
    expect(sets).toBe(1);
  });
  it('does nothing without a fallback', () => {
    const el = img('h/2x.webp');
    avifFailed({ currentTarget: el } as unknown as Event, undefined);
    expect(el.src).toBe('h/2x.webp');
  });
});
