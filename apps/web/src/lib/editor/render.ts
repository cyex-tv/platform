// Drawing an editor frame: the source picture turned into canvas space, then the drawings on it.
// The same code paints the stage (canvas space under the view's zoom and pan), the timeline's
// thumbnails and the output frames the encoder gets (canvas space cropped and scaled), so what
// you see is what uploads.
import { chain, middle, type Affine, type Rect } from './geometry';
import { arrowHead, canvasSize, frameTransform, outSize, outputTransform, paintBounds, shapeBounds, shapesOn, type Doc, type Shape } from './model';

type Ctx = CanvasRenderingContext2D | OffscreenCanvasRenderingContext2D;

/** The text font: the site's own, bold. */
export const TEXT_FONT = (size: number) => `700 ${Math.max(1, Math.round(size))}px "IBM Plex Sans", "Geist", system-ui, sans-serif`;

/**
 * Paints frame `index` of `d` with `view` mapping canvas space to the context's pixels.
 * `src` is that frame's source picture.
 */
export function paintFrame(ctx: Ctx, d: Doc, index: number, src: CanvasImageSource, view: Affine, opts: { shapes?: boolean; alpha?: number } = {}) {
  const frame = d.frames[index];
  if (!frame) return;
  ctx.save();
  ctx.globalAlpha = opts.alpha ?? 1;
  if (frame.turn) {
    // A frame turned on its own can reach past the canvas: only the canvas shows.
    const c = canvasSize(d);
    ctx.setTransform(...view);
    ctx.beginPath();
    ctx.rect(0, 0, c.w, c.h);
    ctx.clip();
  }
  ctx.setTransform(...chain(view, frameTransform(d, frame)));
  ctx.drawImage(src, 0, 0, d.sw, d.sh);
  ctx.restore();
  if (opts.shapes !== false) for (const s of shapesOn(d, frame.id)) drawShape(ctx, s, view, opts.alpha);
}

/** Paints output frame `index`: cropped, scaled, with its drawings, on a cleared context. */
export function paintOutput(ctx: Ctx, d: Doc, index: number, src: CanvasImageSource) {
  const o = outSize(d);
  ctx.setTransform(1, 0, 0, 1, 0, 0);
  ctx.clearRect(0, 0, o.w, o.h);
  ctx.imageSmoothingEnabled = true;
  ctx.imageSmoothingQuality = 'high';
  paintFrame(ctx, d, index, src, outputTransform(d));
}

const hasTwoCoats = (s: Shape) => (s.kind === 'text' && s.outlined) || ((s.kind === 'rect' || s.kind === 'ellipse') && s.filled && s.outlined);

/**
 * Paints drawing `s` with `view` (scale and move only) mapping canvas space to the context's
 * pixels. Soft edges, and see-through drawings with both a fill and an outline, are painted on a
 * layer of their own first, so the blur stretches with the picture and the coats don't add up.
 */
export function drawShape(ctx: Ctx, s: Shape, view: Affine, alpha = 1) {
  const a = alpha * (s.opacity ?? 1);
  if (a <= 0) return;
  ctx.save();
  ctx.globalAlpha = a;
  if ((s.soft ?? 0) > 0 || (a < 1 && hasTwoCoats(s))) {
    const at = layerRect(s, view, ctx.canvas.width, ctx.canvas.height);
    const layer = at && layerFor(s, view, at);
    if (layer) {
      ctx.setTransform(1, 0, 0, 1, 0, 0);
      ctx.imageSmoothingEnabled = true;
      ctx.imageSmoothingQuality = 'high';
      ctx.drawImage(layer, at.x, at.y, at.w, at.h);
    }
  } else trace(ctx, s, view);
  ctx.restore();
}

/** The whole pixels of a W × H context that `s` can touch under `view`; null when none. */
export function layerRect(s: Shape, view: Affine, W: number, H: number): Rect | null {
  const b = paintBounds(s);
  const x = Math.max(0, Math.floor(b.x * view[0] + view[4]));
  const y = Math.max(0, Math.floor(b.y * view[3] + view[5]));
  const w = Math.min(W, Math.ceil((b.x + b.w) * view[0] + view[4])) - x;
  const h = Math.min(H, Math.ceil((b.y + b.h) * view[3] + view[5])) - y;
  return w > 0 && h > 0 ? { x, y, w, h } : null;
}

/** A layer is never wider or taller than this; a bigger one is painted smaller and scaled up. */
const MAX_LAYER = 4096;
/** The least blur a layer is painted with, in its own pixels. */
const MIN_BLUR = 2;
/** Painted layers, newest last: every frame of an animation, and a still stage, reuse them. */
const layers: { s: Shape; key: string; canvas: OffscreenCanvas | HTMLCanvasElement }[] = [];
const KEEP_LAYERS = 24;

function layerFor(s: Shape, view: Affine, at: Rect): OffscreenCanvas | HTMLCanvasElement | null {
  const key = [view[0], view[3], view[4], view[5], at.x, at.y, at.w, at.h].join();
  const found = layers.findIndex((l) => l.s === s && l.key === key);
  if (found >= 0) {
    const [hit] = layers.splice(found, 1);
    layers.push(hit);
    return hit.canvas;
  }
  const soft = s.soft ?? 0;
  // A canvas blurs both ways alike, so a blurred layer keeps the picture's own proportions. A blur
  // of under a pixel can come out as nothing at all: a small view is painted larger, then shrunk.
  let kx = soft ? Math.max(view[0], view[3], MIN_BLUR / soft) : view[0];
  let ky = soft ? kx : view[3];
  const [w, h] = [at.w / view[0], at.h / view[3]];
  const fit = Math.min(1, MAX_LAYER / (w * kx), MAX_LAYER / (h * ky));
  const W = Math.max(1, Math.round(w * kx * fit));
  const H = Math.max(1, Math.round(h * ky * fit));
  kx = W / w;
  ky = H / h;
  const canvas = typeof OffscreenCanvas !== 'undefined' ? new OffscreenCanvas(W, H) : Object.assign(document.createElement('canvas'), { width: W, height: H });
  const c = canvas.getContext('2d') as Ctx | null;
  if (!c) return null;
  const ox = -((at.x - view[4]) / view[0]) * kx;
  const oy = -((at.y - view[5]) / view[3]) * ky;
  if (soft) {
    // The drawing itself lands off the layer and only its shadow on it: a blur that every
    // browser has (Safari has no canvas filters).
    const away = W + paintBounds(s).w * kx + 100;
    c.shadowBlur = soft * Math.min(kx, ky);
    c.shadowOffsetX = away;
    trace(c, s, [kx, 0, 0, ky, ox - away, oy]);
  } else trace(c, s, [kx, 0, 0, ky, ox, oy]);
  layers.push({ s, key, canvas });
  if (layers.length > KEEP_LAYERS) layers.shift();
  return canvas;
}

/** The drawing's own strokes and fills, sharp and opaque. */
function trace(ctx: Ctx, s: Shape, view: Affine) {
  ctx.setTransform(...view);
  if (s.rot) {
    const [cx, cy] = middle(shapeBounds(s));
    ctx.translate(cx, cy);
    ctx.rotate((s.rot * Math.PI) / 180);
    ctx.translate(-cx, -cy);
  }
  ctx.lineCap = 'round';
  ctx.lineJoin = 'round';
  ctx.strokeStyle = s.color;
  ctx.shadowColor = s.color;
  ctx.lineWidth = s.width;
  const p = s.pts;
  switch (s.kind) {
    case 'pen': {
      ctx.beginPath();
      if (p.length <= 2) {
        // A dot: one tap with the pen.
        ctx.fillStyle = s.color;
        ctx.arc(p[0], p[1], s.width / 2, 0, Math.PI * 2);
        ctx.fill();
        return;
      }
      ctx.moveTo(p[0], p[1]);
      // Through the midpoints, so the line is smooth rather than a polygon.
      for (let i = 2; i + 3 < p.length; i += 2) ctx.quadraticCurveTo(p[i], p[i + 1], (p[i] + p[i + 2]) / 2, (p[i + 1] + p[i + 3]) / 2);
      ctx.lineTo(p[p.length - 2], p[p.length - 1]);
      ctx.stroke();
      return;
    }
    case 'line':
    case 'arrow': {
      ctx.beginPath();
      ctx.moveTo(p[0], p[1]);
      ctx.lineTo(p[2], p[3]);
      if (s.kind === 'arrow') {
        const a = Math.atan2(p[3] - p[1], p[2] - p[0]);
        const len = arrowHead(s.width);
        for (const k of [-1, 1]) {
          ctx.moveTo(p[2], p[3]);
          ctx.lineTo(p[2] - len * Math.cos(a + k * 0.5), p[3] - len * Math.sin(a + k * 0.5));
        }
      }
      ctx.stroke();
      return;
    }
    case 'rect':
    case 'ellipse': {
      const { x, y, w, h } = shapeBounds(s);
      const r = Math.min(s.radius ?? 0, w / 2, h / 2);
      ctx.beginPath();
      if (s.kind === 'ellipse') ctx.ellipse(x + w / 2, y + h / 2, w / 2, h / 2, 0, 0, Math.PI * 2);
      else if (r > 0) ctx.roundRect(x, y, w, h, r);
      else ctx.rect(x, y, w, h);
      if (s.filled) {
        ctx.fillStyle = s.fill;
        ctx.shadowColor = s.fill;
        ctx.fill();
        ctx.shadowColor = s.color;
      }
      if (s.outlined || !s.filled) ctx.stroke();
      return;
    }
    case 'text': {
      const [x, y] = p;
      ctx.font = TEXT_FONT(s.size ?? 32);
      ctx.textBaseline = 'top';
      const lines = (s.text ?? '').split('\n');
      const lh = (s.size ?? 32) * 1.2;
      if (s.outlined) {
        ctx.strokeStyle = s.fill;
        ctx.shadowColor = s.fill;
        ctx.lineWidth = s.width * 2;
        lines.forEach((l, i) => ctx.strokeText(l, x, y + i * lh));
      }
      ctx.fillStyle = s.color;
      ctx.shadowColor = s.color;
      lines.forEach((l, i) => ctx.fillText(l, x, y + i * lh));
      return;
    }
  }
}

/** The box of a text drawing: its widest line by its lines. */
export function measureText(ctx: Ctx, text: string, size: number): { w: number; h: number } {
  ctx.save();
  ctx.font = TEXT_FONT(size);
  const lines = text.split('\n');
  const w = Math.max(1, ...lines.map((l) => ctx.measureText(l).width));
  ctx.restore();
  return { w: Math.ceil(w), h: Math.ceil(lines.length * size * 1.2) };
}
