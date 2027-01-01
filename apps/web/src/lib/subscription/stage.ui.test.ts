// When the pieces are drawn, without a GPU: three's renderer is faked, the rest of three is real.
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { BoxGeometry, Group, Mesh, PerspectiveCamera, Raycaster, Vector3 } from 'three';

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
const { BOX, FIT, flyIn, TILE } = await import('./pieces');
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
  /** What the camera sees of an emote's corners, over every angle the piece sways through: each corner on the picture, and whether the box is in front of it. */
  const corners = (u: number) => {
    const camera = new PerspectiveCamera(26, 1, 1, 40);
    camera.position.set(0, 0, 9.2);
    camera.updateMatrixWorld();
    const root = new Group();
    root.scale.setScalar(FIT.import);
    const { w, h, d, wall, y } = BOX;
    const plate = (pw: number, pd: number, x: number, z: number) => {
      const m = new Mesh(new BoxGeometry(pw, h, pd));
      m.position.set(x, y, z);
      root.add(m);
      return m;
    };
    const walls = [1, -1].flatMap((s) => [plate(w, wall, 0, s * (d - wall) / 2), plate(wall, d, s * (w - wall) / 2, 0)]);
    const m = new Group();
    root.add(m);
    flyIn(m, u);
    const out: { x: number; hidden: boolean }[] = [];
    for (const pitch of [0.25, 0.35]) for (const yaw of [-0.78, -0.52, -0.26]) for (const roll of [-0.03, 0.03]) for (const up of [-0.07, 0.07]) {
      root.rotation.set(pitch, yaw, roll);
      root.position.y = up;
      root.updateMatrixWorld(true);
      for (const cx of [-1, 1]) for (const cy of [-1, 1]) for (const cz of [-0.11, 0.3]) {
        const at = m.localToWorld(new Vector3((cx * TILE) / 2, (cy * TILE) / 2, cz));
        const way = at.clone().sub(camera.position);
        const hits = new Raycaster(camera.position, way.clone().normalize(), 0, way.length()).intersectObjects(walls);
        out.push({ x: at.project(camera).x, hidden: hits.length > 0 });
      }
    }
    return out;
  };

  it('come in from outside the picture and end out of sight in the box, never faded or shrunk', () => {
    expect(corners(0).every((c) => c.x < -1)).toBe(true);
    expect(corners(0.999999).filter((c) => !c.hidden)).toEqual([]);
    // On its way down it is seen.
    expect(corners(0.8).some((c) => !c.hidden)).toBe(true);
    const m = new Group();
    for (let u = 0; u < 1; u += 0.05) {
      flyIn(m, u);
      expect(m.scale.x).toBe(1);
    }
  });

  it('sink through the floor of a box that is seen through, never past it', () => {
    const m = new Group();
    const floor = BOX.y - BOX.h / 2;
    for (let u = 0.3; u < 1; u += 0.01) {
      flyIn(m, u, true);
      expect(m.position.y - (TILE * m.scale.y) / 2).toBeGreaterThan(floor);
    }
    flyIn(m, 0.999999, true);
    expect(m.scale.y).toBeLessThan(0.01);
    flyIn(m, 0, true);
    expect(m.scale.y).toBe(1);
  });

  it('go in upright, between the walls', () => {
    const m = new Group();
    let inside = 0;
    for (let u = 0.3; u < 1; u += 0.01) {
      flyIn(m, u);
      if (m.position.y - TILE / 2 > BOX.y + BOX.h / 2) continue;
      inside++;
      expect(Math.abs(m.position.x) + TILE / 2).toBeLessThan(BOX.w / 2 - BOX.wall);
      expect(Math.abs(m.rotation.z)).toBeLessThan(0.02);
      expect(Math.abs(m.rotation.y)).toBeLessThan(0.05);
    }
    expect(inside).toBeGreaterThan(5);
  });
});
