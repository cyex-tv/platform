import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { HOLD_MS, holdToPreview, movedAway } from './hold';

const fire = (el: Element, type: string, init: MouseEventInit = {}) => {
  const ev = new MouseEvent(type, { bubbles: true, cancelable: true, button: 0, ...init });
  Object.defineProperty(ev, 'isPrimary', { value: true });
  el.dispatchEvent(ev);
  return ev;
};

describe('movedAway', () => {
  it('cancels past 10 px, not at or under it', () => {
    expect(movedAway({ x: 0, y: 0 }, { x: 6, y: 8 })).toBe(false);
    expect(movedAway({ x: 0, y: 0 }, { x: 7, y: 8 })).toBe(true);
  });
});

describe('holdToPreview', () => {
  let node: HTMLElement;
  let onhold: ReturnType<typeof vi.fn<(ev: PointerEvent) => void>>;
  let off: void | (() => void);
  beforeEach(() => {
    vi.useFakeTimers();
    node = document.createElement('div');
    node.innerHTML = '<span id="in">tile</span><button id="btn">eye</button>';
    document.body.append(node);
    onhold = vi.fn<(ev: PointerEvent) => void>();
    off = holdToPreview(onhold)(node) as never;
  });
  afterEach(() => {
    if (typeof off === 'function') off();
    node.remove();
    vi.useRealTimers();
  });
  const target = () => node.querySelector('#in')!;

  it('fires after 450 ms and swallows the click that ends the press', () => {
    fire(target(), 'pointerdown');
    vi.advanceTimersByTime(HOLD_MS - 1);
    expect(onhold).not.toHaveBeenCalled();
    vi.advanceTimersByTime(1);
    expect(onhold).toHaveBeenCalledTimes(1);
    fire(target(), 'pointerup');
    const seen = vi.fn();
    node.addEventListener('click', seen);
    const click = fire(target(), 'click');
    expect(click.defaultPrevented).toBe(true);
    expect(seen).not.toHaveBeenCalled();
    // The next, ordinary click goes through.
    expect(fire(target(), 'click').defaultPrevented).toBe(false);
  });
  it('still swallows the click after a long look at the preview, and forgets a release elsewhere', () => {
    fire(target(), 'pointerdown');
    vi.advanceTimersByTime(HOLD_MS);
    // Held for a long while with the preview open, then let go on the tile: no pick.
    vi.advanceTimersByTime(20_000);
    fire(target(), 'pointerup');
    expect(fire(target(), 'click').defaultPrevented).toBe(true);
    // Held, then let go elsewhere (no click on the tile follows): the next click is a plain one.
    fire(target(), 'pointerdown');
    vi.advanceTimersByTime(HOLD_MS);
    fire(document.body, 'pointerup');
    vi.advanceTimersByTime(1);
    expect(fire(target(), 'click').defaultPrevented).toBe(false);
  });
  it('is cancelled by a quick release, by moving more than 10 px and by a scroll', () => {
    fire(target(), 'pointerdown', { clientX: 5, clientY: 5 });
    vi.advanceTimersByTime(200);
    fire(target(), 'pointerup');
    vi.advanceTimersByTime(500);
    fire(target(), 'pointerdown', { clientX: 5, clientY: 5 });
    fire(target(), 'pointermove', { clientX: 5, clientY: 30 });
    vi.advanceTimersByTime(500);
    fire(target(), 'pointerdown', { clientX: 5, clientY: 5 });
    window.dispatchEvent(new Event('scroll'));
    vi.advanceTimersByTime(500);
    expect(onhold).not.toHaveBeenCalled();
    // A small wobble still counts as a hold.
    fire(target(), 'pointerdown', { clientX: 5, clientY: 5 });
    fire(target(), 'pointermove', { clientX: 8, clientY: 9 });
    vi.advanceTimersByTime(450);
    expect(onhold).toHaveBeenCalledTimes(1);
  });
  it('leaves the buttons inside the tile alone and hides only the tile’s context menu', () => {
    fire(node.querySelector('#btn')!, 'pointerdown');
    vi.advanceTimersByTime(600);
    expect(onhold).not.toHaveBeenCalled();
    expect(fire(target(), 'contextmenu').defaultPrevented).toBe(true);
    const outside = document.createElement('p');
    document.body.append(outside);
    expect(fire(outside, 'contextmenu').defaultPrevented).toBe(false);
    outside.remove();
  });
});
