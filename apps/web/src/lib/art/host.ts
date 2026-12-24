// A canvas of its own for the bigger scenes (the hero's logo and backdrop, the gift box): size,
// theme, lens, and drawing only while it is on screen and the tab is visible.
import { Color, OrthographicCamera, PerspectiveCamera, Scene, SRGBColorSpace, WebGLRenderer } from 'three';
import type { SharpLook } from './look';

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
export const prepare = (r: WebGLRenderer, scene: Scene, camera: PerspectiveCamera | OrthographicCamera): Promise<unknown> => r.compileAsync(scene, camera).catch(() => {});

type Options = {
  canvas: HTMLCanvasElement;
  /** What the canvas is as large as. */
  box: HTMLElement;
  look: SharpLook;
  camera: PerspectiveCamera | OrthographicCamera;
  /** Drawn when something changes, never moving. */
  still: boolean;
  /** The canvas has this shape now (CSS pixels). */
  fit(w: number, h: number): void;
  /** Everything in its place, `t` seconds after the start and `dt` after the last frame. How lit it is (1 at rest). */
  pose(t: number, dt: number): number | void;
  onReady?: () => void;
  onFail?: () => void;
};

export type Host = { scene: Scene; start(): void; redraw(): void; dispose(): void };

export function host({ canvas, box, look, camera, still, fit, pose, onReady, onFail }: Options): Host {
  const renderer = webgl(canvas);
  const scene = new Scene();
  let raf = 0;
  let last = 0;
  let clock = 0;
  let seen = true;
  let warm = false;
  let ready = false;
  let gone = false;

  function draw(dt: number) {
    if (gone || !canvas.width) return;
    const level = pose(clock, dt) ?? 1;
    look.frame({ t: clock, level, flash: 0, camera, height: canvas.height });
    renderer.render(scene, camera);
    if (ready) return;
    ready = true;
    onReady?.();
  }
  function loop(now: number) {
    raf = 0;
    const dt = last ? Math.min(0.05, (now - last) / 1000) : 0;
    // Above 60 Hz, every other frame is enough: the motion is slow.
    if (ready && !still && dt > 0 && dt < 0.0125) return kick();
    last = now;
    clock += dt;
    draw(dt);
    if (!still) kick();
  }
  function kick() {
    if (!raf && !gone && warm && seen && !document.hidden) raf = requestAnimationFrame(loop);
  }
  const wake = () => {
    last = 0;
    kick();
  };
  function size() {
    const w = box.clientWidth;
    const h = box.clientHeight;
    if (!w || !h) return;
    // Never under one and a half pixels per point: on an ordinary screen that smooths the thin lines.
    renderer.setPixelRatio(Math.min(Math.max(devicePixelRatio || 1, 1.5), 2));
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
      cancelAnimationFrame(raf);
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
