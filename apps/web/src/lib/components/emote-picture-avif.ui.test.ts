import { fireEvent, render } from '@testing-library/svelte';
import { afterEach, describe, expect, it } from 'vitest';
import { flushSync } from 'svelte';
import EmotePicture from './EmotePicture.svelte';
import { display } from '$lib/dpr.svelte';
import { resetAvifForTests } from '$lib/avif-support';

const f = (name: string) => ({ name, width: 32, height: 32, isStatic: name.includes('_static') });
const still = { host: 'h', animated: false, files: [f('1x.webp'), f('1x.avif'), f('2x.webp'), f('2x.avif')] };
const moving = { host: 'h', animated: true, files: [f('1x.webp'), f('1x_static.webp'), f('1x.avif'), f('1x_static.avif')] };

const src = (emote: never) => {
  const { container, unmount } = render(EmotePicture, { emote });
  const img = container.querySelector('img') as HTMLImageElement;
  return { img, unmount };
};

afterEach(() => {
  display.dpr = 0;
  resetAvifForTests(false, false);
});

describe('EmotePicture and AVIF', () => {
  it('draws a still as AVIF once supported and mounted', () => {
    resetAvifForTests(true, true);
    display.dpr = 1;
    flushSync();
    const { img, unmount } = src(still as never);
    expect(img.getAttribute('src')).toBe('h/1x.avif');
    expect(img.getAttribute('srcset')).toBeNull();
    unmount();
  });

  it('keeps WebP when unsupported, before the check settled, and for the server render', () => {
    display.dpr = 1;
    flushSync();
    resetAvifForTests(false, true);
    expect(src(still as never).img.getAttribute('src')).toBe('h/1x.webp');
    resetAvifForTests(true, false);
    expect(src(still as never).img.getAttribute('src')).toBe('h/1x.webp');
    resetAvifForTests(true, true);
    display.dpr = 0;
    flushSync();
    expect(src(still as never).img.getAttribute('src')).toBe('h/1x.webp');
  });

  it('never gives a playing animated emote an AVIF', () => {
    resetAvifForTests(true, true);
    display.dpr = 1;
    flushSync();
    // Playing: the moving WebP. Frozen by reduced motion (the test DOM may say so): the still AVIF.
    expect(['h/1x.webp', 'h/1x_static.avif']).toContain(src(moving as never).img.getAttribute('src'));
  });

  it('does not swap the src of a loading picture when the answer arrives later', () => {
    display.dpr = 1;
    flushSync();
    resetAvifForTests(false, true);
    const { img } = src(still as never);
    resetAvifForTests(true, true);
    flushSync();
    expect(img.getAttribute('src')).toBe('h/1x.webp');
  });

  it('falls back to the WebP once when the AVIF fails, without looping', async () => {
    resetAvifForTests(true, true);
    display.dpr = 1;
    flushSync();
    const { img } = src(still as never);
    expect(img.getAttribute('src')).toBe('h/1x.avif');
    await fireEvent.error(img);
    expect(img.getAttribute('src')).toBe('h/1x.webp');
    await fireEvent.error(img);
    expect(img.getAttribute('src')).toBe('h/1x.webp');
  });
});
