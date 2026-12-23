// The emote editor's document and every edit on it, pure (model.test.ts). A document never
// changes: each edit returns a new one, which is what undo steps back through (history.ts).
// The pictures themselves (decoded frames) are not in it: a frame points at a source picture by
// index, so duplicating or reordering frames copies no pixels.
import {
  FLIP_H,
  FLIP_V,
  IDENTITY,
  ROT_CCW,
  ROT_CW,
  chain,
  clampRect,
  compose,
  cropToRatio,
  fitScale,
  mapRect,
  middle,
  normalDeg,
  placed,
  scaled,
  turnAbout,
  turnedSize,
  type Affine,
  type Mat,
  type Rect,
  type Size,
} from './geometry';
import { boomerang, changeSpeed, dropEvery, limitFps, moveFrames, reversed, setDelay, shortest } from './timing';

export type Frame = {
  id: number;
  src: number;
  delay: number;
  /** This frame's own turn or mirror about the canvas's middle, on top of the document's. */
  turn?: Mat;
};

export type ShapeKind = 'pen' | 'line' | 'arrow' | 'rect' | 'ellipse' | 'text';
export type Shape = {
  id: number;
  kind: ShapeKind;
  /** pen: x, y, x, y, …; line and arrow: x1, y1, x2, y2; rect, ellipse and text: x, y, w, h. */
  pts: number[];
  color: string;
  /** The fill of a rectangle or ellipse, the outline of text. */
  fill: string;
  width: number;
  filled: boolean;
  outlined: boolean;
  text?: string;
  /** Text: its size in canvas pixels. */
  size?: number;
  /** 0 to 1 (absent: 1), over the whole drawing. */
  opacity?: number;
  /** How far its edges blur, in canvas pixels (absent: 0, sharp). */
  soft?: number;
  /** A rectangle's corner radius in canvas pixels (absent: 0). */
  radius?: number;
  /** Degrees clockwise about the middle of its box (absent: 0). Lines turn by their ends instead. */
  rot?: number;
  /** The frames (ids) it is drawn on; null on every frame. */
  frames: readonly number[] | null;
};

export type Doc = {
  /** The source pictures' size (as imported). */
  sw: number;
  sh: number;
  orient: Mat;
  /** In canvas space (the source turned and mirrored), whole pixels. */
  crop: Rect;
  /** The output scale of the crop: the output is crop × (sx, sy). */
  sx: number;
  sy: number;
  frames: readonly Frame[];
  shapes: readonly Shape[];
  nextId: number;
  /**
   * Playback speed, 1 as the frames are timed (absent: 1). The frames keep their own delays; the
   * upload is timed by `exportFrames`. 0 freezes the animation: the upload is a still of the frame
   * on show.
   */
  speed?: number;
};

/** A new document for `delays.length` source pictures of sw × sh, one frame each. */
export function createDoc(sw: number, sh: number, delays: readonly number[]): Doc {
  return {
    sw,
    sh,
    orient: IDENTITY,
    crop: { x: 0, y: 0, w: sw, h: sh },
    sx: 1,
    sy: 1,
    frames: delays.map((delay, i) => ({ id: i + 1, src: i, delay })),
    shapes: [],
    nextId: delays.length + 1,
  };
}

/** The canvas (turned source) size. */
export const canvasSize = (d: Doc): Size => turnedSize(d.orient, d.sw, d.sh);
/** The output size. */
export const outSize = (d: Doc): Size => scaled(d.crop, d.sx, d.sy);
/** Source → canvas. */
export const orientTransform = (d: Doc): Affine => placed(d.orient, d.sw, d.sh);
/** Canvas → output. */
export const outputTransform = (d: Doc): Affine => {
  const o = outSize(d);
  const kx = o.w / d.crop.w;
  const ky = o.h / d.crop.h;
  return [kx, 0, 0, ky, -d.crop.x * kx, -d.crop.y * ky];
};

// ---- Crop and size ----

export function setCrop(d: Doc, r: Rect): Doc {
  const c = canvasSize(d);
  const crop = clampRect(r, c.w, c.h);
  return same(crop, d.crop) ? d : { ...d, crop };
}

const same = (a: Rect, b: Rect) => a.x === b.x && a.y === b.y && a.w === b.w && a.h === b.h;

export const resetCrop = (d: Doc): Doc => setCrop(d, { x: 0, y: 0, ...canvasSize(d) });

/** Shortens the crop to `tall` times its width (height / width) when it is taller, keeping its middle. */
export function cropNoTaller(d: Doc, tall: number): Doc {
  if (d.crop.h / d.crop.w <= tall) return d;
  const h = Math.max(1, Math.floor(d.crop.w * tall));
  return setCrop(d, { x: d.crop.x, y: d.crop.y + Math.round((d.crop.h - h) / 2), w: d.crop.w, h });
}

/** Narrows the crop to `ratio` (width / height) when it is wider, keeping its middle. */
export function cropNoWider(d: Doc, ratio: number): Doc {
  if (d.crop.w / d.crop.h <= ratio) return d;
  const w = Math.max(1, Math.floor(d.crop.h * ratio));
  return setCrop(d, { x: d.crop.x + Math.round((d.crop.w - w) / 2), y: d.crop.y, w, h: d.crop.h });
}

/** The crop at `ratio`, as large as the canvas allows, centred. */
export function cropRatio(d: Doc, ratio: number): Doc {
  const c = canvasSize(d);
  return setCrop(d, cropToRatio(c.w, c.h, ratio));
}

/** The output `w` × `h` (stretched when it doesn't match the crop's shape). */
export function resize(d: Doc, w: number, h: number): Doc {
  const sx = Math.max(1, Math.round(w)) / d.crop.w;
  const sy = Math.max(1, Math.round(h)) / d.crop.h;
  return sx === d.sx && sy === d.sy ? d : { ...d, sx, sy };
}

/** The output as wide as `w`, its height following the crop's shape. */
export function resizeKeep(d: Doc, w: number, side: 'w' | 'h' = 'w'): Doc {
  const s = side === 'w' ? Math.max(1, Math.round(w)) / d.crop.w : Math.max(1, Math.round(w)) / d.crop.h;
  // The other side of a stretched output keeps its proportion to this one.
  const k = side === 'w' ? d.sy / d.sx : d.sx / d.sy;
  return side === 'w' ? { ...d, sx: s, sy: s * k } : { ...d, sy: s, sx: s * k };
}

/** Scales the output by `k` (both sides). */
export const scaleBy = (d: Doc, k: number): Doc => ({ ...d, sx: d.sx * k, sy: d.sy * k });

/** The output within `max` px on its longer side. */
export function fitTo(d: Doc, max: number): Doc {
  const o = outSize(d);
  const k = fitScale(o.w, o.h, max);
  if (k >= 1) return d;
  // Exactly `max` on the longer side, whatever the rounding.
  const w = o.w >= o.h ? max : Math.max(1, Math.round(o.w * k));
  const h = o.h > o.w ? max : Math.max(1, Math.round(o.h * k));
  return resize(d, Math.min(w, max), Math.min(h, max));
}

export const isStretched = (d: Doc) => Math.abs(d.sx - d.sy) > 1e-9;

// ---- Turning ----

/** Turns or mirrors the canvas with `op`; the crop and the drawings turn with it. */
function turn(d: Doc, op: Mat): Doc {
  const before = canvasSize(d);
  const t = placed(op, before.w, before.h);
  const orient = compose(op, d.orient);
  const shapes = d.shapes.map((s) => mapShape(s, t));
  // A frame's own turn comes after the document's, so it is carried over to the turned canvas.
  const back: Mat = [op[0], op[2], op[1], op[3]];
  const frames = d.frames.some((f) => f.turn) ? d.frames.map((f) => (f.turn ? { ...f, turn: compose(op, compose(f.turn, back)) } : f)) : d.frames;
  const next = { ...d, orient, shapes, frames };
  // A quarter turn swaps the output's sides along with the crop's.
  const quarter = op[0] === 0;
  return { ...next, crop: clampRect(mapRect(t, d.crop), ...whole(canvasSize(next))), sx: quarter ? d.sy : d.sx, sy: quarter ? d.sx : d.sy };
}

const whole = (s: Size): [number, number] => [s.w, s.h];

export const rotateCw = (d: Doc) => turn(d, ROT_CW);
export const rotateCcw = (d: Doc) => turn(d, ROT_CCW);
export const flipH = (d: Doc) => turn(d, FLIP_H);
export const flipV = (d: Doc) => turn(d, FLIP_V);

/** Turns or mirrors only the pictures of the frames at `picked`, about the canvas's middle. */
export function turnFrames(d: Doc, op: Mat, picked: Iterable<number>): Doc {
  const set = indexSet(picked);
  return {
    ...d,
    frames: d.frames.map((f, i) => {
      if (!set.has(i)) return f;
      const turn = compose(op, f.turn ?? IDENTITY);
      const { turn: _, ...plain } = f;
      return turn.every((v, k) => v === IDENTITY[k]) ? plain : { ...plain, turn };
    }),
  };
}

/** Source → canvas for frame `f`: the document's turn, then the frame's own. */
export function frameTransform(d: Doc, f: Frame): Affine {
  const base = orientTransform(d);
  if (!f.turn) return base;
  const c = canvasSize(d);
  const [a, b, x, y] = f.turn;
  return chain([a, b, x, y, c.w / 2 - (a * c.w + x * c.h) / 2, c.h / 2 - (b * c.w + y * c.h) / 2], base);
}

function mapShape(shape: Shape, t: Affine): Shape {
  // Mirrored, a drawing's own turn goes the other way.
  const s = shape.rot && t[0] * t[3] - t[1] * t[2] < 0 ? { ...shape, rot: normalDeg(-shape.rot) } : shape;
  if (s.kind === 'pen' || s.kind === 'line' || s.kind === 'arrow') {
    const pts: number[] = [];
    for (let i = 0; i + 1 < s.pts.length; i += 2) pts.push(t[0] * s.pts[i] + t[2] * s.pts[i + 1] + t[4], t[1] * s.pts[i] + t[3] * s.pts[i + 1] + t[5]);
    return { ...s, pts };
  }
  const [x, y, w, h] = s.pts;
  if (s.kind === 'text') {
    // Text stays upright: its box moves with its middle.
    const cx = x + w / 2;
    const cy = y + h / 2;
    const nx = t[0] * cx + t[2] * cy + t[4];
    const ny = t[1] * cx + t[3] * cy + t[5];
    return { ...s, pts: [nx - w / 2, ny - h / 2, w, h] };
  }
  const r = mapRect(t, { x, y, w, h });
  return { ...s, pts: [r.x, r.y, r.w, r.h] };
}

// ---- Frames ----

const indexSet = (picked: Iterable<number>) => new Set(picked);

/** Removes the frames at `picked` (indices); the last frame can't go. Their drawings go too. */
export function deleteFrames(d: Doc, picked: Iterable<number>): Doc {
  const set = indexSet(picked);
  const frames = d.frames.filter((_, i) => !set.has(i));
  if (!frames.length || frames.length === d.frames.length) return d;
  return keepDrawings(d, frames);
}

/** Keeps only the frames from `from` to `to` (indices, inclusive). */
export function trim(d: Doc, from: number, to: number): Doc {
  const a = Math.max(0, Math.min(from, to));
  const b = Math.min(d.frames.length - 1, Math.max(from, to));
  const drop = d.frames.map((_, i) => i).filter((i) => i < a || i > b);
  return deleteFrames(d, drop);
}

/**
 * A copy of each frame at `picked` right after it. A drawing on that frame alone is copied with
 * it; one on several frames shows on the copy too.
 */
export function duplicateFrames(d: Doc, picked: Iterable<number>): Doc {
  const set = indexSet(picked);
  let nextId = d.nextId;
  const frames: Frame[] = [];
  const own: Shape[] = [];
  const copies = new Map<number, number>();
  d.frames.forEach((f, i) => {
    frames.push(f);
    if (!set.has(i)) return;
    const copy = { ...f, id: nextId++ };
    frames.push(copy);
    copies.set(f.id, copy.id);
    for (const s of d.shapes) if (s.frames?.length === 1 && s.frames[0] === f.id) own.push({ ...s, id: nextId++, frames: [copy.id] });
  });
  const shapes = [...d.shapes.map((s) => (s.frames && s.frames.length > 1 ? onCopies(s, copies) : s)), ...own];
  return set.size ? { ...d, frames, shapes, nextId } : d;
}

/** `s` shown on the copies of its frames too (`copies`: frame id → its copy's id). */
function onCopies(s: Shape, copies: ReadonlyMap<number, number>): Shape {
  const more = s.frames?.flatMap((id) => copies.get(id) ?? []) ?? [];
  return s.frames && more.length ? { ...s, frames: [...s.frames, ...more] } : s;
}

export const moveFramesTo = (d: Doc, picked: Iterable<number>, to: number): Doc => ({ ...d, frames: moveFrames(d.frames, indexSet(picked), to) });
export const reverseFrames = (d: Doc): Doc => ({ ...d, frames: reversed(d.frames) });

export function boomerangFrames(d: Doc): Doc {
  let nextId = d.nextId;
  const copies = new Map<number, number>();
  const frames = boomerang(d.frames, (f) => {
    copies.set(f.id, nextId);
    return { ...f, id: nextId++ };
  });
  return { ...d, frames, nextId, shapes: d.shapes.map((s) => onCopies(s, copies)) };
}

export const speedFrames = (d: Doc, speed: number): Doc => ({ ...d, frames: changeSpeed(d.frames, speed) });

/** The slowest and fastest playback speed (0 is frozen, 20 is 2000%). */
export const MAX_SPEED = 20;
export const speedOf = (d: Doc) => d.speed ?? 1;
/** `d` at playback speed `speed` (0 to 20, clamped). */
export function setSpeed(d: Doc, speed: number): Doc {
  const s = Math.max(0, Math.min(MAX_SPEED, Number.isFinite(speed) ? speed : 1));
  return s === speedOf(d) ? d : { ...d, speed: s };
}

/** Whether the upload is a still because the speed is 0 (an animation frozen on one frame). */
export const frozen = (d: Doc) => d.frames.length > 1 && speedOf(d) <= 0;

/**
 * The frames as they upload. At speed 1 the frames themselves. At 0, one frame: the one at
 * `current`. Otherwise every delay times 1 / speed; when that makes a frame shorter than
 * `minDelay` (and the frames were within it at speed 1), the animation is sampled every
 * `minDelay` ms (frames merged or dropped, `limitFps`) so it plays at the right speed and never
 * faster than the frame-rate rule. Too fast at speed 1 stays as it is (the rule says so).
 */
export function exportFrames(d: Doc, current: number, minDelay: number): readonly Frame[] {
  const s = speedOf(d);
  if (d.frames.length < 2 || s === 1) return d.frames;
  if (s <= 0) return [{ ...d.frames[Math.max(0, Math.min(d.frames.length - 1, current))], delay: 0 }];
  const sped = changeSpeed(d.frames, s);
  return shortest(d.frames) >= minDelay && shortest(sped) < minDelay ? limitFps(sped, minDelay) : sped;
}

/** `d` as it uploads: its frames timed by `exportFrames`, at speed 1. */
export function exportDoc(d: Doc, current: number, minDelay: number): Doc {
  const frames = exportFrames(d, current, minDelay);
  return frames === d.frames ? d : { ...d, frames, speed: 1 };
}
export const delayFrames = (d: Doc, delay: number, picked?: Iterable<number>): Doc => {
  const set = picked ? indexSet(picked) : null;
  return { ...d, frames: setDelay(d.frames, delay, set ? (_, i) => set.has(i) : undefined) };
};
export const dropEveryFrames = (d: Doc, n = 2): Doc => keepDrawings(d, dropEvery(d.frames, n));
export const limitFpsFrames = (d: Doc, minDelay: number): Doc => keepDrawings(d, limitFps(d.frames, minDelay));

/** Frames after a resample: drawings on a frame that is gone go too. */
function keepDrawings(d: Doc, frames: Frame[]): Doc {
  const ids = new Set(frames.map((f) => f.id));
  const shapes = d.shapes.flatMap((s) => {
    if (!s.frames) return s;
    const left = s.frames.filter((id) => ids.has(id));
    return left.length === s.frames.length ? s : left.length ? { ...s, frames: left } : [];
  });
  return { ...d, frames, shapes };
}

// ---- Drawings ----

export function addShape(d: Doc, s: Omit<Shape, 'id'>): { doc: Doc; id: number } {
  const id = d.nextId;
  return { doc: { ...d, shapes: [...d.shapes, { ...s, id }], nextId: id + 1 }, id };
}

export function updateShape(d: Doc, id: number, patch: Partial<Shape>): Doc {
  return { ...d, shapes: d.shapes.map((s) => (s.id === id ? { ...s, ...patch } : s)) };
}

/** Whether drawing `s` shows on frame `frameId`. */
export const shownOn = (s: Shape, frameId: number) => !s.frames || s.frames.includes(frameId);

/** The drawings shown on frame `frameId`. */
export const shapesOn = (d: Doc, frameId: number) => d.shapes.filter((s) => shownOn(s, frameId));

/**
 * Readies drawing `id` for an edit on the frames `ids` only (null: wherever it shows). When it
 * also shows on other frames it splits: the original stays there, and a copy (whose id is
 * returned) takes its place on `ids`.
 */
export function detachShape(d: Doc, id: number, ids: readonly number[] | null): { doc: Doc; id: number } {
  const s = d.shapes.find((x) => x.id === id);
  if (!s || !ids) return { doc: d, id };
  const shown = s.frames ?? d.frames.map((f) => f.id);
  const inside = shown.filter((f) => ids.includes(f));
  const outside = shown.filter((f) => !ids.includes(f));
  if (!inside.length || !outside.length) return { doc: d, id };
  const shapes = d.shapes.flatMap((x) => (x.id === id ? [{ ...x, frames: outside }, { ...x, id: d.nextId, frames: inside }] : x));
  return { doc: { ...d, shapes, nextId: d.nextId + 1 }, id: d.nextId };
}

/** Removes drawing `id` from the frames `ids` (null: altogether). */
export function deleteShape(d: Doc, id: number, ids: readonly number[] | null = null): Doc {
  const at = detachShape(d, id, ids);
  return { ...at.doc, shapes: at.doc.shapes.filter((s) => s.id !== at.id) };
}

/** Shows drawing `id` on the frames `ids` (null: every frame). */
export const setShapeFrames = (d: Doc, id: number, ids: readonly number[] | null): Doc => updateShape(d, id, { frames: ids && ids.length < d.frames.length ? ids : null });

/** A copy of drawing `id` on top of it, moved by `by` px, on the same frames. */
export function duplicateShape(d: Doc, id: number, by: number): { doc: Doc; id: number } {
  const i = d.shapes.findIndex((s) => s.id === id);
  if (i < 0) return { doc: d, id };
  const copy = { ...moveShape(d.shapes[i], by, by), id: d.nextId };
  return { doc: { ...d, shapes: [...d.shapes.slice(0, i + 1), copy, ...d.shapes.slice(i + 1)], nextId: d.nextId + 1 }, id: copy.id };
}

/** Moves drawing `id` one step forward (1) or back (-1), past the next drawing it shares a frame with. */
export function reorderShape(d: Doc, id: number, by: 1 | -1): Doc {
  const i = d.shapes.findIndex((s) => s.id === id);
  if (i < 0) return d;
  const s = d.shapes[i];
  const meets = (o: Shape) => !s.frames || !o.frames || o.frames.some((f) => s.frames!.includes(f));
  let j = i + by;
  while (j >= 0 && j < d.shapes.length && !meets(d.shapes[j])) j += by;
  if (j < 0 || j >= d.shapes.length) return d;
  const shapes = d.shapes.filter((x) => x !== s);
  shapes.splice(j, 0, s);
  return { ...d, shapes };
}

/** Lines and arrows are set by their two ends; everything else by its box. */
export const isLine = (s: Pick<Shape, 'kind'>) => s.kind === 'line' || s.kind === 'arrow';

/** A drawing's angle in degrees: a line's own direction, else how far its box is turned. */
export const shapeAngle = (s: Shape): number => (isLine(s) ? normalDeg((Math.atan2(s.pts[3] - s.pts[1], s.pts[2] - s.pts[0]) * 180) / Math.PI) : (s.rot ?? 0));

/** `s` at `deg` degrees, turned about its middle. */
export function turnShape(s: Shape, deg: number): Shape {
  if (!isLine(s)) return { ...s, rot: normalDeg(deg) };
  const [cx, cy] = middle(shapeBounds(s));
  const by = deg - shapeAngle(s);
  return { ...s, pts: [...turnAbout(s.pts[0], s.pts[1], cx, cy, by), ...turnAbout(s.pts[2], s.pts[3], cx, cy, by)] };
}

/** The length of an arrow's two head strokes. */
export const arrowHead = (width: number) => Math.max(8, width * 4);

/** Everything drawing `s` can paint on, in canvas space: its turned box, its line and its blur. */
export function paintBounds(s: Shape): Rect {
  const b = shapeBounds(s);
  const [cx, cy] = middle(b);
  const xs: number[] = [];
  const ys: number[] = [];
  for (const [x, y] of [[b.x, b.y], [b.x + b.w, b.y], [b.x + b.w, b.y + b.h], [b.x, b.y + b.h]]) {
    const [px, py] = turnAbout(x, y, cx, cy, s.rot ?? 0);
    xs.push(px);
    ys.push(py);
  }
  // Letters can reach past the measured box (accents, slants).
  const over = s.kind === 'text' ? (s.outlined ? s.width : 0) + (s.size ?? 32) * 0.3 : s.width / 2 + (s.kind === 'arrow' ? arrowHead(s.width) : 0);
  const p = over + (s.soft ?? 0) * 2 + 1;
  const x = Math.min(...xs) - p;
  const y = Math.min(...ys) - p;
  return { x, y, w: Math.max(...xs) + p - x, h: Math.max(...ys) + p - y };
}

/** A shape's bounds in canvas space. */
export function shapeBounds(s: Shape): Rect {
  if (s.kind === 'rect' || s.kind === 'ellipse' || s.kind === 'text') {
    const [x, y, w, h] = s.pts;
    return { x: Math.min(x, x + w), y: Math.min(y, y + h), w: Math.abs(w), h: Math.abs(h) };
  }
  let x1 = Infinity;
  let y1 = Infinity;
  let x2 = -Infinity;
  let y2 = -Infinity;
  for (let i = 0; i + 1 < s.pts.length; i += 2) {
    x1 = Math.min(x1, s.pts[i]);
    x2 = Math.max(x2, s.pts[i]);
    y1 = Math.min(y1, s.pts[i + 1]);
    y2 = Math.max(y2, s.pts[i + 1]);
  }
  return { x: x1, y: y1, w: x2 - x1, h: y2 - y1 };
}

/** Moves a shape by (dx, dy). */
export function moveShape(s: Shape, dx: number, dy: number): Shape {
  if (s.kind === 'rect' || s.kind === 'ellipse' || s.kind === 'text') return { ...s, pts: [s.pts[0] + dx, s.pts[1] + dy, s.pts[2], s.pts[3]] };
  return { ...s, pts: s.pts.map((v, i) => v + (i % 2 ? dy : dx)) };
}

/** Scales a shape from `from` (its bounds at the start) to `to`. Text scales its size. */
export function fitShape(s: Shape, from: Rect, to: Rect): Shape {
  const kx = from.w ? to.w / from.w : 1;
  const ky = from.h ? to.h / from.h : 1;
  const mx = (x: number) => to.x + (x - from.x) * kx;
  const my = (y: number) => to.y + (y - from.y) * ky;
  if (s.kind === 'text') {
    const k = Math.max(0.05, Math.min(Math.abs(kx), Math.abs(ky)));
    return { ...s, size: Math.max(4, (s.size ?? 32) * k), pts: [to.x, to.y, s.pts[2] * k, s.pts[3] * k] };
  }
  if (s.kind === 'rect' || s.kind === 'ellipse') return { ...s, pts: [to.x, to.y, to.w, to.h] };
  return { ...s, pts: s.pts.map((v, i) => (i % 2 ? my(v) : mx(v))) };
}

export const framesAll = (d: Doc) => d.frames.map((_, i) => i);
export { fitScale };
