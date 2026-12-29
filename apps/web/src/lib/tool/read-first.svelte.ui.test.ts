// A second in front of the person before a button that hands something over works, and from the start
// again each time the window or the tab comes back.
import { flushSync } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { readFirst, timing } from './read-first.svelte';

let focused = true;
let visible = true;
let shown = $state(true);
let read!: ReturnType<typeof readFirst>;
let stop = () => {};

const mount = () => {
  stop = $effect.root(() => {
    read = readFirst(() => shown);
  });
  flushSync();
};
const say = (type: 'focus' | 'blur') => window.dispatchEvent(new Event(type));

beforeEach(() => {
  vi.useFakeTimers();
  focused = visible = true;
  shown = true;
  vi.spyOn(document, 'hasFocus').mockImplementation(() => focused);
  vi.spyOn(document, 'visibilityState', 'get').mockImplementation(() => (visible ? 'visible' : 'hidden'));
});
afterEach(() => {
  stop();
  vi.restoreAllMocks();
  vi.useRealTimers();
});

describe('readFirst', () => {
  it('is done after one second in a visible, focused window', () => {
    expect(timing.read).toBe(1000);
    mount();
    vi.advanceTimersByTime(999);
    expect(read.done).toBe(false);
    vi.advanceTimersByTime(1);
    expect(read.done).toBe(true);
  });

  it('counts again when the window gets focus', () => {
    mount();
    vi.advanceTimersByTime(5000);
    focused = false;
    say('blur');
    expect(read.done).toBe(false);
    vi.advanceTimersByTime(5000);
    expect(read.done).toBe(false);
    focused = true;
    say('focus');
    vi.advanceTimersByTime(999);
    expect(read.done).toBe(false);
    vi.advanceTimersByTime(1);
    expect(read.done).toBe(true);
  });

  it('counts again when the tab comes back into view', () => {
    mount();
    vi.advanceTimersByTime(5000);
    visible = false;
    document.dispatchEvent(new Event('visibilitychange'));
    vi.advanceTimersByTime(5000);
    expect(read.done).toBe(false);
    visible = true;
    document.dispatchEvent(new Event('visibilitychange'));
    expect(read.done).toBe(false);
    vi.advanceTimersByTime(1000);
    expect(read.done).toBe(true);
  });

  it('counts only while the card is there', () => {
    shown = false;
    mount();
    vi.advanceTimersByTime(5000);
    expect(read.done).toBe(false);
    shown = true;
    flushSync();
    vi.advanceTimersByTime(1000);
    expect(read.done).toBe(true);
    shown = false;
    flushSync();
    expect(read.done).toBe(false);
  });
});
