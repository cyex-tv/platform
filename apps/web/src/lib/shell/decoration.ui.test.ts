import { render, cleanup } from '@testing-library/svelte';
import { afterEach, expect, it, vi } from 'vitest';
import AmbientField from './AmbientField.svelte';
import BannerArt from '../profile/BannerArt.svelte';
import SubArt from '../subscription/SubArt.svelte';

const scene = vi.hoisted(() => ({ resize: vi.fn(), run: vi.fn(), dispose: vi.fn() }));
const mount = vi.hoisted(() => vi.fn(() => ({ level: vi.fn(), burst: vi.fn(), dispose: vi.fn() })));
vi.mock('../art/load', () => ({ loadBanner: async () => ({ bannerScene: () => scene }), loadPieces: async () => ({ mountArt: mount }) }));
vi.mock('../home/settle', () => ({ settled: async () => {} }));
vi.mock('../home/capable', () => ({
  capable: (env: { reducedMotion: boolean }) => !env.reducedMotion,
  readEnv: () => ({ reducedMotion: true }),
  motionReduced: () => matchMedia('(prefers-reduced-motion: reduce)').matches,
}));

function preference() {
  const pref = Object.assign(new EventTarget(), { matches: true });
  vi.stubGlobal('matchMedia', (query: string) => query.includes('prefers-reduced-motion') ? pref :
    Object.assign(new EventTarget(), { matches: true }));
  return (matches: boolean) => {
    pref.matches = matches;
    pref.dispatchEvent(new Event('change'));
  };
}

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

it('draws visible still particles without a running frame loop, including after resize', () => {
  const change = preference();
  vi.stubGlobal('CanvasRenderingContext2D', class {});
  const gradient = () => ({ addColorStop() {} });
  const ctx = { createLinearGradient: gradient, createRadialGradient: gradient, fillRect() {},
    clearRect: vi.fn(), setTransform() {}, drawImage: vi.fn(), save() {}, restore() {}, scale() {}, translate() {} };
  vi.spyOn(HTMLCanvasElement.prototype, 'getContext').mockReturnValue(ctx as unknown as CanvasRenderingContext2D);
  const frame = vi.fn(() => 17);
  const cancel = vi.fn();
  vi.stubGlobal('requestAnimationFrame', frame);
  vi.stubGlobal('cancelAnimationFrame', cancel);
  const { container } = render(AmbientField);
  expect(container.querySelector('canvas')?.hidden).toBe(false);
  expect(ctx.drawImage).toHaveBeenCalled();
  window.dispatchEvent(new Event('resize'));
  expect(ctx.clearRect).toHaveBeenCalledTimes(2);
  expect(frame).not.toHaveBeenCalled();
  change(false);
  expect(frame).toHaveBeenCalledTimes(1);
  change(true);
  expect(cancel).toHaveBeenLastCalledWith(17);
  expect(frame).toHaveBeenCalledTimes(1);
});

it('asks for a frame only when the next picture is due', () => {
  vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout'] });
  try {
    const change = preference();
    vi.stubGlobal('CanvasRenderingContext2D', class {});
    const gradient = () => ({ addColorStop() {} });
    const ctx = { createLinearGradient: gradient, createRadialGradient: gradient, fillRect() {},
      clearRect: vi.fn(), setTransform() {}, drawImage() {}, save() {}, restore() {}, scale() {}, translate() {} };
    vi.spyOn(HTMLCanvasElement.prototype, 'getContext').mockReturnValue(ctx as unknown as CanvasRenderingContext2D);
    const frame = vi.fn((_: FrameRequestCallback) => 1);
    vi.stubGlobal('requestAnimationFrame', frame);
    vi.stubGlobal('cancelAnimationFrame', () => {});
    render(AmbientField);
    change(false);
    frame.mock.lastCall![0](1000);
    expect(ctx.clearRect).toHaveBeenCalledTimes(3); // mounted, motion on, the first moving picture
    expect(frame).toHaveBeenCalledTimes(1);
    vi.advanceTimersByTime(24);
    expect(frame).toHaveBeenCalledTimes(2);
    frame.mock.lastCall![0](1025); // too early: the next frame, no picture
    expect(ctx.clearRect).toHaveBeenCalledTimes(3);
    expect(frame).toHaveBeenCalledTimes(3);
    frame.mock.lastCall![0](1033);
    expect(ctx.clearRect).toHaveBeenCalledTimes(4);
    change(true);
    vi.advanceTimersByTime(100);
    expect(frame).toHaveBeenCalledTimes(3);
  } finally {
    vi.useRealTimers();
  }
});

it('keeps the entire banner on screen when motion changes', async () => {
  const change = preference();
  vi.spyOn(HTMLElement.prototype, 'getBoundingClientRect').mockReturnValue(new DOMRect(0, 0, 720, 100));
  vi.stubGlobal('IntersectionObserver', class {
    constructor(private cb: (entries: { isIntersecting: boolean }[]) => void) {}
    observe() { this.cb([{ isIntersecting: true }]); }
    disconnect() {}
  });
  const { container } = render(BannerArt);
  await vi.waitFor(() => expect(scene.run).toHaveBeenCalledWith(false));
  expect(scene.resize).toHaveBeenCalledWith(704, 100);
  change(false);
  expect(scene.run).toHaveBeenLastCalledWith(true);
  change(true);
  expect(scene.run).toHaveBeenLastCalledWith(false);
  expect(container.querySelector('.field.live')).not.toBeNull();
  expect(scene.dispose).not.toHaveBeenCalled();
});

it('shows a piece’s picture, one for each theme, until it is live', () => {
  preference();
  const { container } = render(SubArt, { kind: 'discord' });
  expect([...container.querySelectorAll('img')].map((i) => i.getAttribute('src'))).toEqual(['/home/crystal/art-discord-dark.webp', '/home/crystal/art-discord-light.webp']);
});

it('starts a piece only once it comes near the screen', async () => {
  preference();
  mount.mockClear();
  let near: (seen: { isIntersecting: boolean }[]) => void = () => {};
  vi.stubGlobal('IntersectionObserver', class {
    constructor(cb: typeof near) { near = cb; }
    observe() {}
    disconnect() {}
  });
  render(SubArt, { kind: 'coin' });
  near([{ isIntersecting: false }]);
  await new Promise((r) => setTimeout(r, 20));
  expect(mount).not.toHaveBeenCalled();
  near([{ isIntersecting: true }]);
  await vi.waitFor(() => expect(mount).toHaveBeenCalledTimes(1));
});

it('renders a static object on a capable desktop with reduced motion', async () => {
  preference();
  render(SubArt, { kind: 'coin' });
  await vi.waitFor(() => expect(mount).toHaveBeenCalledWith(expect.any(HTMLCanvasElement), 'coin', expect.objectContaining({ still: true })));
});
