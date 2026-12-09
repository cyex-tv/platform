import { fireEvent, render } from '@testing-library/svelte';
import { afterEach, describe, expect, it } from 'vitest';
import { flushSync } from 'svelte';
import PauseHarness from '$lib/test/PauseHarness.svelte';
import { display } from '$lib/dpr.svelte';
import { PAUSE_EMOTES_KEY, readPauseEmotes } from '$lib/account/settings';
import { pauseEmotes, setPauseEmotes, syncPauseEmotes } from '$lib/shell/pause-emotes.svelte';

const f = (name: string) => ({ name, width: 32, height: 32, isStatic: name.includes('_static') });
const moving = { host: 'h', animated: true, files: [f('1x.webp'), f('1x_static.webp')] };

const draw = () => {
  display.dpr = 1;
  flushSync();
  const { container } = render(PauseHarness, { emote: moving as never });
  return { img: container.querySelector('img') as HTMLImageElement, link: container.querySelector('a') as HTMLAnchorElement };
};

afterEach(() => {
  delete document.documentElement.dataset.motion;
  setPauseEmotes(false);
  localStorage.clear();
  display.dpr = 0;
});

describe('pause animated emotes', () => {
  it('reads and saves the choice', () => {
    expect(readPauseEmotes('1')).toBe(true);
    expect(readPauseEmotes(null)).toBe(false);
    setPauseEmotes(true);
    expect(localStorage.getItem(PAUSE_EMOTES_KEY)).toBe('1');
    pauseEmotes.on = false;
    syncPauseEmotes();
    expect(pauseEmotes.on).toBe(true);
    setPauseEmotes(false);
    expect(localStorage.getItem(PAUSE_EMOTES_KEY)).toBeNull();
  });

  it('shows the still while paused and plays on hover and focus of the tile', async () => {
    document.documentElement.dataset.motion = 'full';
    setPauseEmotes(true);
    const { img, link } = draw();
    flushSync();
    expect(img.getAttribute('src')).toBe('h/1x_static.webp');
    await fireEvent.pointerEnter(link);
    expect(img.getAttribute('src')).toBe('h/1x.webp');
    await fireEvent.pointerLeave(link);
    expect(img.getAttribute('src')).toBe('h/1x_static.webp');
    await fireEvent.focusIn(link);
    expect(img.getAttribute('src')).toBe('h/1x.webp');
  });

  it('plays always when not paused', () => {
    document.documentElement.dataset.motion = 'full';
    expect(draw().img.getAttribute('src')).toBe('h/1x.webp');
  });

  it('never plays under reduced motion, hovered or not', async () => {
    document.documentElement.dataset.motion = 'reduce';
    setPauseEmotes(true);
    const { img, link } = draw();
    await fireEvent.pointerEnter(link);
    expect(img.getAttribute('src')).toBe('h/1x_static.webp');
  });
});
