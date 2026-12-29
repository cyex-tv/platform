// A pop-up keeps the size it opened at as its least, so it never shrinks and jumps while open. When
// the window itself changes width (a phone turned, a window resized), that least is measured
// again: it used to stay at the old width and hang off the screen (2026/12/17).
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { installDialogRules } from './dialogs';

let undo: () => void;
let d: HTMLDialogElement;

const setWindow = (w: number) => Object.defineProperty(window, 'innerWidth', { value: w, configurable: true });
const flush = () => new Promise((r) => setTimeout(r, 0));

beforeEach(() => {
  vi.stubGlobal(
    'ResizeObserver',
    class {
      observe() {}
      disconnect() {}
    },
  );
  vi.stubGlobal('requestAnimationFrame', (f: FrameRequestCallback) => {
    f(0);
    return 0;
  });
  setWindow(1280);
  undo = installDialogRules();
  d = document.createElement('dialog');
  // Laid out like .perms-dialog: min(640px, 100vw - 24px), and never under its inline least.
  Object.defineProperty(d, 'offsetWidth', {
    get: () => Math.max(Math.min(640, window.innerWidth - 24), parseFloat(d.style.minWidth) || 0),
  });
  Object.defineProperty(d, 'offsetHeight', { get: () => 500, configurable: true });
  document.body.append(d);
});
afterEach(() => {
  undo();
  d.remove();
  vi.unstubAllGlobals();
});

it('keeps the width it opened at while the window stays the same', async () => {
  d.setAttribute('open', '');
  await flush();
  expect(d.style.minWidth).toBe('640px');
});

it('fits a narrower window again instead of hanging off it', async () => {
  d.setAttribute('open', '');
  await flush();
  setWindow(400);
  window.dispatchEvent(new Event('resize'));
  expect(d.style.minWidth).toBe('376px');
  expect(d.offsetWidth).toBeLessThanOrEqual(400);
});

it('lets go of its least size once closed', async () => {
  d.setAttribute('open', '');
  await flush();
  d.removeAttribute('open');
  await flush();
  expect(d.style.minWidth).toBe('');
});

it('measures again in a wider window too, so it keeps no height from the narrow layout', async () => {
  let height = 579;
  Object.defineProperty(d, 'offsetHeight', { get: () => Math.max(height, parseFloat(d.style.minHeight) || 0), configurable: true });
  setWindow(375);
  window.dispatchEvent(new Event('resize'));
  d.setAttribute('open', '');
  await flush();
  expect(d.style.minHeight).toBe('579px');
  height = 340;
  setWindow(1440);
  window.dispatchEvent(new Event('resize'));
  expect(d.style.minHeight).toBe('340px');
});
