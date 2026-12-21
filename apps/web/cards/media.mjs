import sharp from 'sharp';
import { createCanvas, ImageData } from '@napi-rs/canvas';

sharp.cache(false);
sharp.concurrency(1);

export function source(url, cdn, avatar) {
  if (!url) return null;
  const u = new URL(url);
  if (u.protocol !== 'https:' || u.username || u.password) return null;
  if (u.origin === new URL(cdn).origin && /^\/(?:emotes|avatars|cosmetics\/(?:badges|paints))\/[a-f0-9]{64}\/[1-48]x(?:_static)?\.webp$/.test(u.pathname)) return u;
  if (avatar && (u.origin === 'https://static-cdn.jtvnw.net' || u.origin === 'https://files.kick.com')) return u;
  return null;
}

async function download(url) {
  const response = await fetch(url, { redirect: 'error', signal: AbortSignal.timeout(2400) });
  if (!response.ok || !response.body) throw new Error('Asset unavailable');
  const chunks = [];
  let size = 0;
  for await (const chunk of response.body) {
    size += chunk.length;
    if (size > 4_000_000) throw new Error('Asset too large');
    chunks.push(chunk);
  }
  return Buffer.concat(chunks);
}

// Bound both the compressed file and its expanded animation. Oversized animations
// still get a poster. Only accept raster formats, never remote SVG or documents.
export async function decode(bytes, max, budget = 10_000_000) {
  const raster = bytes[0] === 0xff && bytes[1] === 0xd8 || bytes.toString('ascii', 0, 4) === 'RIFF' ||
    bytes.toString('ascii', 1, 4) === 'PNG' || bytes.toString('ascii', 0, 3) === 'GIF';
  if (!raster) throw new Error('Unsupported artwork');
  const limitInputPixels = 10_000_000;
  const meta = await sharp(bytes, { limitInputPixels }).metadata();
  const height = meta.pageHeight || meta.height;
  const pages = meta.pages || 1;
  const animated = pages > 1 && pages <= 240 && meta.width * height * pages <= budget;
  const { data, info } = await sharp(bytes, { animated, limitInputPixels })
    .resize(max, max, { fit: 'inside', withoutEnlargement: true }).toColourspace('srgb')
    .ensureAlpha().raw().toBuffer({ resolveWithObject: true });
  const frames = animated ? pages : 1;
  const h = info.height / frames;
  const canvas = createCanvas(info.width, h);
  const ctx = canvas.getContext('2d');
  const stride = info.width * h * 4;
  let duration = 0;
  const ends = Array.from({ length: frames }, (_, i) => duration += Math.max(20, meta.delay?.[i] || 100));
  let last = -1;
  return {
    duration: animated ? duration : 0,
    ends,
    canvas,
    at(time, period) {
      // Extend an existing resting frame when a short extra hold joins two different loops.
      const elapsed = period % duration && duration < period && period - duration <= 1000
        ? Math.min(time, duration - 1) : time % duration;
      const i = ends.findIndex(end => elapsed < end);
      if (i === last) return false;
      ctx.putImageData(new ImageData(new Uint8ClampedArray(data.buffer, data.byteOffset + i * stride, stride), info.width, h), 0, 0);
      last = i;
      return true;
    },
  };
}

export async function media(card, cdn) {
  const result = {};
  await Promise.all(Object.entries({ avatar: 256, badge: 72, texture: 512, image: 512 }).map(async ([key, max]) => {
    try {
      const url = source(card[key], cdn, key === 'avatar');
      if (url) result[key] = await decode(await download(url), max, key === 'image' ? 10_000_000 : 2_000_000);
    } catch {
      // A missing optional picture should not take down the entire preview.
    }
  }));
  if (card.kind === 'emote' && !result.image) throw new Error('Missing emote');
  return result;
}
