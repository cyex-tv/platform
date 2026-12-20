import type { Engine } from './engine/index.js';
import { importFile } from '../editor/media';
import { PICTURE_RULES } from '../cosmetics/upload';

export const pictureTypes = 'image/png,image/jpeg,image/gif,image/apng,image/webp,image/avif,.avif,.apng';

export function pictureFile(src: string) {
  const parts = /^data:image\/(png|apng|jpeg|gif|webp|avif);base64,/i.exec(src);
  if (!parts || src.length > 12_000_000) throw new Error('Unsupported picture.');
  const bytes = atob(src.slice(parts[0].length));
  return new File([Uint8Array.from(bytes, (x) => x.charCodeAt(0))], 'layer.' + parts[1], { type: 'image/' + parts[1] });
}

export function embed(file: File): Promise<string> {
  if (file.size > PICTURE_RULES.paint.maxBytes) throw new Error('Choose a picture up to 8 MB.');
  return new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => resolve(String(reader.result));
    reader.onerror = () => reject(reader.error);
    reader.readAsDataURL(file);
  });
}

// Retain original file bytes in the project. Decoded frames live only in the renderer.
export async function cachePicture(PL: Engine, src: string, signal: AbortSignal) {
  if (PL.imageCache[src]) return;
  const max = PICTURE_RULES.paint;
  const remaining = 48_000_000 - Object.values(PL.imageCache).reduce((sum, p) =>
    sum + p.w * p.h * (p.frames?.length ?? 1), 0);
  if (remaining <= 0) throw new Error('The picture layers are too large. Use fewer frames or smaller pictures.');
  const got = await importFile(pictureFile(src), { side: max.maxSide, frames: max.maxFrames, pixels: remaining }, () => {}, signal);
  try {
    const { width: w, height: h, bitmaps, delays } = got;
    if (w !== got.scaledWidth || h !== got.scaledHeight || got.frames !== bitmaps.length || w * h * bitmaps.length > remaining)
      throw new Error('This layer is too large at its original size. Trim or resize it in the editor.');
    const cv = document.createElement('canvas');
    cv.width = w;
    cv.height = h;
    const ctx = cv.getContext('2d', { willReadFrequently: true })!;
    const frames = bitmaps.map((bitmap) => {
      ctx.clearRect(0, 0, w, h);
      ctx.drawImage(bitmap, 0, 0);
      return ctx.getImageData(0, 0, w, h).data;
    });
    if (!signal.aborted) PL.imageCache[src] = { w, h, data: frames[0], ...(frames.length > 1 ? { frames, delays } : {}) };
  } finally {
    for (const bitmap of got.bitmaps) bitmap.close();
  }
}
