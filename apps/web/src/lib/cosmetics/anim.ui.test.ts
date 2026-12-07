import { render } from '@testing-library/svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { flushSync } from 'svelte';
import BadgeIcon from './BadgeIcon.svelte';
import { display } from '$lib/dpr.svelte';
import { page } from './anim.svelte';

// The page's queue, replaced: the test says when an animation has "loaded".
const { want } = vi.hoisted(() => ({ want: vi.fn() }));
vi.mock('./animQueue', () => ({ animations: { want } }));

const host = 'https://cdn.cyex.tv/cosmetics/badges/abc';
const file = (name: string, px: number) => ({ name, width: px, height: px, isStatic: name.includes('_static') });
const files = [file('1x.webp', 18), file('1x_static.webp', 18), file('2x.webp', 36), file('2x_static.webp', 36), file('4x.webp', 72), file('4x_static.webp', 72)];
const badge = { name: 'Star', tooltip: 'A star', image: { id: 'i', kind: 'BADGE', host, animated: true, ready: true, width: 72, height: 72, files } } as never;

let loaded: () => void = () => {};
let seen: ((on: boolean) => void) | undefined;
beforeEach(() => {
  document.documentElement.dataset.motion = 'full';
  display.dpr = 1;
  want.mockImplementation((_url: string, cb: () => void) => {
    loaded = cb;
    return () => {};
  });
  // One observer for the page: it reports every tile on screen at once.
  globalThis.IntersectionObserver = class {
    constructor(private cb: (l: { target: Element; isIntersecting: boolean }[]) => void) {
      seen = (on) => this.cb([...document.querySelectorAll('img')].map((target) => ({ target, isIntersecting: on })));
    }
    observe() {}
    unobserve() {}
    disconnect() {}
  } as never;
});
afterEach(() => {
  delete document.documentElement.dataset.motion;
  display.dpr = 0;
  page.hidden = false;
  want.mockReset();
  delete (globalThis as { IntersectionObserver?: unknown }).IntersectionObserver;
});

const src = (c: HTMLElement) => c.querySelector('img')!.getAttribute('src');

describe('an animated badge', () => {
  it('draws its still at once, asks for the animation only on screen, and swaps once loaded', async () => {
    const { container } = render(BadgeIcon, { badge, size: 18 });
    expect(src(container)).toBe(`${host}/1x_static.webp`);
    expect(want).not.toHaveBeenCalled();
    seen!(true);
    flushSync();
    expect(want).toHaveBeenCalledWith(`${host}/1x.webp`, expect.any(Function));
    expect(src(container)).toBe(`${host}/1x_static.webp`);
    loaded();
    flushSync();
    expect(src(container)).toBe(`${host}/1x.webp`);
  });

  it('goes back to its still off screen and when the tab is hidden, and returns', () => {
    const { container } = render(BadgeIcon, { badge, size: 18 });
    seen!(true);
    flushSync();
    loaded();
    flushSync();
    seen!(false);
    flushSync();
    expect(src(container)).toBe(`${host}/1x_static.webp`);
    seen!(true);
    flushSync();
    loaded();
    flushSync();
    expect(src(container)).toBe(`${host}/1x.webp`);
    page.hidden = true;
    flushSync();
    expect(src(container)).toBe(`${host}/1x_static.webp`);
    page.hidden = false;
    flushSync();
    loaded();
    flushSync();
    expect(src(container)).toBe(`${host}/1x.webp`);
  });

  it('never asks under reduced motion', () => {
    document.documentElement.dataset.motion = 'reduce';
    const { container } = render(BadgeIcon, { badge, size: 18 });
    seen?.(true);
    flushSync();
    expect(want).not.toHaveBeenCalled();
    expect(src(container)).toBe(`${host}/1x_static.webp`);
  });

  it('draws a still badge as it is and never asks', () => {
    const still = { ...(badge as object), image: { ...(badge as { image: object }).image, animated: false, files: [file('1x.webp', 18)] } } as never;
    const { container } = render(BadgeIcon, { badge: still, size: 18 });
    seen?.(true);
    flushSync();
    expect(want).not.toHaveBeenCalled();
    expect(src(container)).toBe(`${host}/1x.webp`);
  });
});
