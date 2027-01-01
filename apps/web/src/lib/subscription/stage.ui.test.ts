// When the pieces are drawn, without a GPU: three's renderer is faked, the rest of three is real.
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { Group } from 'three';

const render = vi.fn();
let compile = () => Promise.resolve();
let canvases: HTMLCanvasElement[] = [];
vi.mock('three', async (orig) => ({
  ...(await orig<typeof import('three')>()),
  WebGLRenderer: vi.fn(function ({ canvas }: { canvas: HTMLCanvasElement }) {
    canvases.push(canvas);
    return {
      domElement: { height: 0 }, render, setPixelRatio() {}, setClearColor() {}, setScissorTest() {}, setViewport() {}, setScissor() {}, setSize() {}, getSize: () => {},
      compileAsync: () => compile(), dispose() {}, forceContextLoss() {},
    };
  }),
}));
const { mountPiece } = await import('./stage');
const { BOX, flyIn } = await import('./pieces');
const { PATIENCE } = await import('$lib/art/host');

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
const stage = () => {
  const canvas = document.createElement('canvas');
  Object.defineProperties(canvas, { clientWidth: { value: 100 }, clientHeight: { value: 100 } });
  canvas.getContext = (() => ({ clearRect() {}, drawImage() {} })) as unknown as typeof canvas.getContext;
  return canvas;
};
const showAll = () => watching.forEach((w) => w.tell(true));
const look = () => ({ build: { ink: () => new Group(), matte: () => new Group(), neon: () => new Group(), glass: () => new Group() }, paint() {}, frame() {}, dispose() {} });

describe('a piece on the stage', () => {
  beforeEach(() => {
    watching = [];
    frames = [];
    render.mockReset();
    compile = () => Promise.resolve();
    canvases = [];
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
    const art = mountPiece(look as never, stage(), 'coin');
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

  it('one that can’t be drawn leaves the others moving', async () => {
    const broken = vi.fn();
    const frame = vi.fn();
    const a = mountPiece((() => ({ ...look(), frame: () => { throw new Error('no'); } })) as never, stage(), 'badge', { onFail: broken });
    const b = mountPiece((() => ({ ...look(), frame })) as never, stage(), 'coin');
    await Promise.resolve();
    await Promise.resolve();
    showAll();
    run(10);
    expect(broken).toHaveBeenCalledTimes(1);
    expect(frame.mock.calls.length).toBeGreaterThan(8);
    a.dispose();
    b.dispose();
  });

  it('is drawn even when its shaders never report ready', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout'] });
    compile = () => new Promise(() => {});
    const art = mountPiece(look as never, stage(), 'coin');
    showAll();
    run(5);
    expect(render).not.toHaveBeenCalled();
    await vi.advanceTimersByTimeAsync(PATIENCE);
    run(5);
    expect(render).toHaveBeenCalled();
    art.dispose();
    vi.useRealTimers();
  });

  it('tells every piece when the context is lost, and the next one gets a new context', () => {
    const lost = [vi.fn(), vi.fn()];
    const arts = lost.map((onFail) => mountPiece(look as never, stage(), 'coin', { onFail }));
    expect(canvases).toHaveLength(1);
    canvases[0].dispatchEvent(new Event('webglcontextlost'));
    for (const f of lost) expect(f).toHaveBeenCalledTimes(1);
    const next = mountPiece(look as never, stage(), 'coin');
    expect(canvases).toHaveLength(2);
    // The old ones going away doesn't take the new context with them.
    arts.forEach((a) => a.dispose());
    const beside = mountPiece(look as never, stage(), 'coin');
    expect(canvases).toHaveLength(2);
    next.dispose();
    beside.dispose();
  });

  it('keeps moving on a device that draws only a few pictures a second', async () => {
    const at: number[] = [];
    const art = mountPiece((() => ({ ...look(), frame: ({ t }: { t: number }) => at.push(t) })) as never, stage(), 'coin');
    await Promise.resolve();
    await Promise.resolve();
    showAll();
    for (let i = 0; i < 5; i++) {
      now += 400;
      for (const f of frames.splice(0)) f(now);
    }
    expect(at.length).toBeGreaterThan(3);
    for (let i = 1; i < at.length; i++) expect(at[i]).toBeGreaterThan(at[i - 1]);
    art.dispose();
  });
});

describe('the emotes on their way into the box', () => {
  it('appear and vanish unseen, so the loop has no seam, and go in straight, between its walls', () => {
    const m = new Group();
    for (const u of [0, 0.999999]) {
      flyIn(m, u);
      expect(m.scale.x).toBeLessThan(0.01);
    }
    for (let u = 0.5; u < 1; u += 0.02) {
      flyIn(m, u);
      if (m.position.y - 0.45 > BOX.y + BOX.h / 2) continue;
      expect(Math.abs(m.position.x)).toBeLessThan(0.05);
      expect(Math.abs(m.rotation.z)).toBeLessThan(0.02);
    }
    // Under the front's edge before it is gone.
    flyIn(m, 0.95);
    expect(m.position.y + 0.44).toBeLessThan(BOX.y + BOX.h / 2);
  });
});
