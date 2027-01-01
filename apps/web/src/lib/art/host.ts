// A canvas of its own for the bigger scenes (the hero's logo and backdrop, the gift box): size,
// theme, lens, and drawing only while it is on screen and the tab is visible.
import { Color, OrthographicCamera, PerspectiveCamera, Scene, SRGBColorSpace, WebGLRenderer } from 'three';
import type { SharpLook } from './look';
import { GAP, overdue, ticker } from './pace';

const css = (name: string) => getComputedStyle(document.documentElement).getPropertyValue(name).trim();
export const isLight = () => document.documentElement.dataset.theme === 'light';
/** The theme's accent, on its look. */
export const paint = (look: SharpLook) => look.paint(isLight(), new Color(css('--accent') || (isLight() ? '#14e6ff' : '#145aff')));

export function webgl(canvas: HTMLCanvasElement): WebGLRenderer {
  const r = new WebGLRenderer({ canvas, antialias: true, alpha: true, powerPreference: 'low-power' });
  r.outputColorSpace = SRGBColorSpace;
  r.setClearColor(0x000000, 0);
  return r;
}

/** The shaders get built beside the page's own work: drawing before that would hold everything up. */
export const prepare = (r: WebGLRenderer, scene: Scene, camera: PerspectiveCamera | OrthographicCamera): Promise<void> =>
  new Promise((done) => {
    // Some drivers never say that they are finished: drawing late beats never drawing.
    setTimeout(done, PATIENCE);
    try {
      r.compileAsync(scene, camera).then(() => done(), () => done());
    } catch {
      done();
    }
  });
/** How long building the shaders may take before the object is drawn anyway (ms). */
export const PATIENCE = 5000;

/** Pixels per point. Never under one and a half: on an ordinary screen that smooths the thin lines. */
export const ratioFor = (dpr: number): number => Math.min(Math.max(dpr || 1, 1.5), 2);
/** Pixels the page's main picture starts with, and the most it gets on a graphics card with room to spare. */
const START = 3.1e6;
const MOST = 6e6;
/**
 * The same for the page's main picture, `w` by `h` points large: three steps, finest first, and
 * which to start with. Two pixels for each of the screen's, both ways, so the browser takes the
 * plain average of four (one and a half on a dense screen, where that is plenty); then one for one,
 * however dense the screen or far the zoom; then ratioFor.
 */
export function fineRatios(dpr: number, w: number, h: number): { steps: number[]; start: number } {
  const own = Math.max(1, dpr || 1);
  const pixels = (r: number) => w * h * r * r;
  const most = Math.sqrt(START / (w * h));
  const low = Math.min(ratioFor(dpr), most);
  const once = Math.max(low, Math.min(own, most));
  const best = own * (own < 2 ? 2 : 1.5);
  return { steps: [pixels(best) <= MOST ? best : once, once, low], start: own < 2 && pixels(best) <= START ? 0 : 1 };
}
/** Frames keep running over this (ms): a coarser picture, for good. */
const FINE_MS = 26;
/** A finer picture may take the graphics card this long (ms). */
const FREE_MS = 4;

/** How long the graphics card needs for a picture: the middle one of a few. Never answers where the browser doesn't tell. */
function stopwatch(renderer: WebGLRenderer) {
  const gl = renderer.getContext() as WebGL2RenderingContext;
  const ext = gl.getExtension('EXT_disjoint_timer_query_webgl2') as { TIME_ELAPSED_EXT: number; GPU_DISJOINT_EXT: number } | null;
  let query: WebGLQuery | null = null;
  const times: number[] = [];
  return (picture: () => void): number | null => {
    if (!ext) {
      picture();
      return null;
    }
    if (query && gl.getQueryParameter(query, gl.QUERY_RESULT_AVAILABLE)) {
      if (!gl.getParameter(ext.GPU_DISJOINT_EXT)) times.push(gl.getQueryParameter(query, gl.QUERY_RESULT) / 1e6);
      gl.deleteQuery(query);
      query = null;
    }
    const mine = !query && (query = gl.createQuery());
    if (mine) gl.beginQuery(ext.TIME_ELAPSED_EXT, mine);
    picture();
    if (mine) gl.endQuery(ext.TIME_ELAPSED_EXT);
    return times.length < 15 ? null : times.sort((a, b) => a - b)[7];
  };
}

type Options = {
  canvas: HTMLCanvasElement;
  /** What the canvas is as large as. */
  box: HTMLElement;
  look: SharpLook;
  camera: PerspectiveCamera | OrthographicCamera;
  /** Drawn when something changes, never moving. */
  still: boolean;
  /** The page's main picture: drawn finer (fineRatios), as far as the device keeps up. */
  fine?: boolean;
  /** The least time between two pictures (ms). */
  gap?: number | (() => number);
  /** The canvas has this shape now (CSS pixels). */
  fit(w: number, h: number): void;
  /** Everything in its place, `t` seconds after the start and `dt` after the last frame. How lit it is (1 at rest). */
  pose(t: number, dt: number): number | void;
  onReady?: () => void;
  onFail?: () => void;
};

export type Host = { scene: Scene; start(): void; redraw(): void; dispose(): void };

export function host({ canvas, box, look, camera, still, fine = false, gap = GAP, fit, pose, onReady, onFail }: Options): Host {
  const renderer = webgl(canvas);
  const scene = new Scene();
  let last = 0;
  let clock = 0;
  let seen = true;
  let warm = false;
  let ready = false;
  let gone = false;
  const heavy = overdue(FINE_MS);
  // The step of fineRatios in use, for which screen, and the watch while a finer one may still be tried.
  let step = 0;
  let dpr = 0;
  let late = false;
  let timed: ReturnType<typeof stopwatch> | null = null;
  const frames = ticker(gap, loop);

  function draw(dt: number) {
    if (gone || !canvas.width) return;
    const level = pose(clock, dt) ?? 1;
    look.frame({ t: clock, level, flash: 0, camera, height: canvas.height });
    const picture = () => renderer.render(scene, camera);
    if (timed && ready && dt) {
      const ms = timed(picture);
      if (ms !== null) finer(ms);
    } else picture();
    if (ready) return;
    ready = true;
    onReady?.();
  }
  /** A picture takes the graphics card `ms`: with enough room to spare, on to the finer one. */
  function finer(ms: number) {
    timed = null;
    const { steps } = fineRatios(devicePixelRatio, box.clientWidth, box.clientHeight);
    if (!step || steps[step - 1] === steps[step] || ms * (steps[step - 1] / steps[step]) ** 2 > FREE_MS) return;
    step--;
    size();
  }
  function loop(now: number) {
    const dt = last ? Math.min(0.05, (now - last) / 1000) : 0;
    if (fine && ready && last && heavy(now - last)) {
      late = true;
      timed = null;
      step++;
      size();
    }
    last = now;
    clock += dt;
    draw(dt);
    if (!still) kick();
  }
  function kick() {
    if (!gone && warm && seen && !document.hidden) frames.next();
  }
  const wake = () => {
    last = 0;
    kick();
  };
  function size() {
    const w = box.clientWidth;
    const h = box.clientHeight;
    if (!w || !h) return;
    let ratio = ratioFor(devicePixelRatio);
    if (fine) {
      const { steps, start } = fineRatios(devicePixelRatio, w, h);
      // Another screen, or the page zoomed: chosen anew, but never finer again on a device that ran late.
      if (dpr !== devicePixelRatio) {
        dpr = devicePixelRatio;
        step = late ? Math.max(step, start) : start;
        timed = late || !step ? null : stopwatch(renderer);
      }
      if (step >= steps.length) fine = false;
      else ratio = steps[step];
    }
    renderer.setPixelRatio(ratio);
    renderer.setSize(w, h, false);
    fit(w, h);
    camera.updateProjectionMatrix();
    // The canvas was cleared: drawn again before it is shown.
    if (ready) draw(0);
    else wake();
  }
  const colours = () => {
    paint(look);
    if (ready) draw(0);
  };
  const theme = new MutationObserver(colours);
  const io = new IntersectionObserver(([e]) => {
    seen = e.isIntersecting;
    if (seen) wake();
  });
  const ro = new ResizeObserver(size);
  const lost = (e: Event) => {
    e.preventDefault();
    onFail?.();
  };
  return {
    scene,
    start() {
      paint(look);
      theme.observe(document.documentElement, { attributes: true, attributeFilter: ['data-theme', 'data-platform', 'style'] });
      io.observe(box);
      ro.observe(box);
      document.addEventListener('visibilitychange', wake);
      canvas.addEventListener('webglcontextlost', lost);
      size();
      void prepare(renderer, scene, camera).then(() => {
        warm = true;
        wake();
      });
    },
    redraw: () => ready && draw(0),
    dispose() {
      gone = true;
      frames.stop();
      theme.disconnect();
      io.disconnect();
      ro.disconnect();
      document.removeEventListener('visibilitychange', wake);
      canvas.removeEventListener('webglcontextlost', lost);
      look.dispose();
      renderer.dispose();
      renderer.forceContextLoss();
    },
  };
}
