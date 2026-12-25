// When the pieces are drawn, without a GPU: three's renderer is faked, the rest of three is real.
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { Group } from 'three';

const render = vi.fn();
vi.mock('three', async (orig) => ({
  ...(await orig<typeof import('three')>()),
  WebGLRenderer: vi.fn(function () {
    return {
      domElement: { height: 0 }, render, setPixelRatio() {}, setClearColor() {}, setScissorTest() {}, setViewport() {}, setScissor() {}, setSize() {}, getSize: () => {},
      compileAsync: () => Promise.resolve(), dispose() {}, forceContextLoss() {},
    };
  }),
}));
const { mountPiece } = await import('./stage');

/** One per observer: `margin` tells which. */
let watching: { margin: string; tell: (on: boolean) => void }[] = [];
let frames: FrameRequestCallback[] = [];
let now = 0;
/** This many frames of a 60 Hz screen. */
const run = (n: number) => {
  for (let i = 0; i < n; i++) {
    now += 1000 / 60;
    for (const f of frames.splice(0)) f(now);
  }
};
const look = () => ({ build: { ink: () => new Group(), matte: () => new Group(), neon: () => new Group(), glass: () => new Group() }, paint() {}, frame() {}, dispose() {} });

describe('a piece on the stage', () => {
  beforeEach(() => {
    watching = [];
    frames = [];
    render.mockClear();
    vi.stubGlobal('requestAnimationFrame', (f: FrameRequestCallback) => frames.push(f));
    vi.stubGlobal('cancelAnimationFrame', () => {});
    vi.stubGlobal('ResizeObserver', class { observe() {} disconnect() {} });
    vi.stubGlobal('IntersectionObserver', class {
      constructor(f: (e: { isIntersecting: boolean }[]) => void, o?: { rootMargin?: string }) {
        watching.push({ margin: o?.rootMargin ?? '', tell: (on) => f([{ isIntersecting: on }]) });
      }
      observe() {}
      disconnect() {}
    });
  });
  afterEach(() => vi.unstubAllGlobals());

  it('is drawn once when it comes near, moves on screen and stops off it', async () => {
    const canvas = document.createElement('canvas');
    Object.defineProperties(canvas, { clientWidth: { value: 100 }, clientHeight: { value: 100 } });
    canvas.getContext = (() => ({ clearRect() {}, drawImage() {} })) as unknown as typeof canvas.getContext;
    const art = mountPiece(look as never, canvas, 'coin');
    await Promise.resolve();
    await Promise.resolve();
    const near = watching.find((w) => w.margin)!;
    const shown = watching.find((w) => !w.margin)!;
    run(5);
    expect(render).toHaveBeenCalledTimes(0);
    near.tell(true);
    run(10);
    expect(render).toHaveBeenCalledTimes(1);
    shown.tell(true);
    run(10);
    expect(render).toHaveBeenCalledTimes(11);
    shown.tell(false);
    run(10);
    expect(render.mock.calls.length).toBeLessThanOrEqual(12);
    expect(frames).toHaveLength(0);
    art.dispose();
  });
});
