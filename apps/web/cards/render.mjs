import { createRequire } from 'node:module';
import { layout } from './layout.mjs';

const gifenc = createRequire(import.meta.url)('gifenc');

// Match small existing cycles exactly. For incompatible periods keep playback speed,
// allowing a short hold before repeating. Bound the work for long or high-FPS uploads.
export function periodOf(assets) {
  const lengths = assets.map(a => a.duration).filter(Boolean);
  if (!lengths.length) return 0;
  const longest = Math.max(...lengths);
  for (let t = longest; t <= 8000; t += 10) {
    if (lengths.every(d => t % d === 0)) return t;
  }
  for (let t = longest; t <= Math.min(8000, longest + 1000); t += 10) {
    if (lengths.every(d => t % d === 0 || t - d <= 1000) && lengths.some(d => t % d === 0 && d !== longest)) return t;
  }
  return Math.min(longest, 8000);
}

// Encode just the changed rectangle. A moving badge should not cost a full frame.
function changed(a, b, [x, y, w, h]) {
  const prev = new Uint32Array(a.buffer, a.byteOffset, 500000);
  const next = new Uint32Array(b.buffer, b.byteOffset, w * h);
  let left = x + w, right = x, top = y + h, bottom = y;
  for (let row = y; row < y + h; row++) {
    const start = row * 1000;
    const lo = (start + x) * 4;
    const hi = lo + w * 4;
    const offset = (row - y) * w;
    if (!a.compare(b, offset * 4, (offset + w) * 4, lo, hi)) continue;
    top = Math.min(row, top);
    bottom = row;
    for (let i = x; i < left; i++) {
      if (prev[start + i] !== next[offset + i - x]) { left = i; break; }
    }
    for (let i = x + w - 1; i > right; i--) {
      if (prev[start + i] !== next[offset + i - x]) { right = i; break; }
    }
  }
  return top > bottom ? null : [left, top, right - left + 1, bottom - top + 1];
}

// Follow the original presentation times, including long holds. GIF delays are
// in centiseconds. Keep at least 20 ms between changes and before the loop.
function timeline(assets, period) {
  const times = new Set();
  for (const { duration, ends } of assets) {
    if (!duration) continue;
    const hold = period % duration && period > duration && period - duration <= 1000;
    for (let start = 0; start < period; start += duration) {
      for (const end of ends) {
        const time = Math.ceil((start + end) / 10) * 10;
        if (time <= period - 20 && !(hold && end === duration)) times.add(time);
      }
      if (hold) break;
    }
  }
  return [...times].sort((a, b) => a - b);
}

// Reuse the nearest palette entry for each RGB565 bucket across the entire GIF.
// Index 255 means the previous frame already contains this colour.
function mapper(palette) {
  const cache = new Uint8Array(65536).fill(255);
  return (r, g, b) => {
    const key = ((r & 248) << 8) | ((g & 252) << 3) | (b >> 3);
    if (cache[key] !== 255) return cache[key];
    let best = Infinity;
    for (let i = 0; i < palette.length; i++) {
      const colour = palette[i];
      const dr = r - colour[0], dg = g - colour[1], db = b - colour[2];
      const distance = dr * dr + dg * dg + db * db;
      if (distance < best) {
        best = distance;
        cache[key] = i;
      }
    }
    return cache[key];
  };
}

// gifenc 1.0.3 writes every image at (0,0). After the first frame, its
// 8-byte graphic control extension precedes the GIF image descriptor.
function writeRegion(encoder, pixels, [left, top, w, h], delay, palette) {
  const start = encoder.bytesView().length;
  encoder.writeFrame(pixels, w, h, { palette, dispose: 1, delay, transparent: true, transparentIndex: 255 });
  if (!start) return;
  const bytes = encoder.bytesView();
  if (bytes[start] !== 0x21 || bytes[start + 8] !== 0x2c) throw new Error('Unexpected GIF descriptor');
  const view = new DataView(bytes.buffer, bytes.byteOffset + start + 9, 4);
  view.setUint16(0, left, true);
  view.setUint16(2, top, true);
}

const MAX_BYTES = 3_000_000;
const MAX_FRAMES = 120;

export async function compose(card, media) {
  const assets = Object.values(media);
  const period = Math.round(periodOf(assets) / 10) * 10;
  for (const asset of assets) asset.at(0, period);
  const { draw, region, surface } = await layout(card, media);
  if (!period) return draw().toBuffer('image/png');
  const encoder = gifenc.GIFEncoder();
  // Sample across the loop once. A single palette avoids flicker and keeps the logo
  // and portraits legible even when the emote changes colour.
  const times = timeline(assets, period);
  // Include the first transition. Equally spaced time samples can all land
  // on the same colour of an alternating badge.
  const picks = [...new Set([0, times[0], times[Math.floor(times.length / 3)],
    times[Math.floor(2 * times.length / 3)], times.at(-1)])].filter(t => t !== undefined);
  const samples = new Uint8Array(4 * 12500 * picks.length);
  for (const [i, time] of picks.entries()) {
    for (const asset of assets) asset.at(time, period);
    const frame = draw().data();
    const words = new Uint32Array(frame.buffer, frame.byteOffset, 500000);
    const slice = new Uint32Array(samples.buffer, i * 12500 * 4, 12500);
    for (let j = 0; j < slice.length; j++) slice[j] = words[j * 40 + (j % 37)];
  }
  const palette = gifenc.quantize(samples, 255, { format: 'rgb444' });
  while (palette.length < 255) palette.push(palette[0]);
  // Index 255 is reserved for unchanged pixels.
  for (const asset of assets) asset.at(0, period);
  const previous = Buffer.from(draw().data());
  const patch = surface(region);
  const index = mapper(palette);
  const indices = new Uint8Array(500000);
  let bounds = [0, 0, 1000, 500];
  let since = 0;
  let frames = 0;
  let firstSize = 0;
  // Allow another 100 kB per second for longer loops. The hard limit
  // still applies if a late frame is unusually expensive.
  const targetBytes = Math.min(1_850_000, 1_100_000 + period * 100);
  for (let i = 0; i <= times.length; i++) {
    const done = i === times.length;
    const time = done ? period : times[i];
    const bytes = encoder.bytesView().length;
    // Reserve room for the pending frame. Spread the remaining samples over
    // the whole loop instead of truncating it when a wide emote is expensive.
    const mean = (bytes - firstSize) / Math.max(1, frames - 1);
    const budget = Math.min(MAX_FRAMES - frames, mean ? Math.floor((targetBytes - bytes) * .95 / mean) : MAX_FRAMES);
    if (!done && (time - since < 20 || budget < 2 ||
        (times.length - i >= budget && (time - since) * budget < period - since))) continue;
    await new Promise(resolve => setImmediate(resolve));
    let dirty = false;
    if (!done) for (const asset of assets) if (asset.at(time, period)) dirty = true;
    if (!done && !dirty) continue;
    const next = done ? null : patch().data();
    const area = done ? null : changed(previous, next, region);
    if (!done && !area) continue;
    const [left, top, w, h] = bounds;
    const pixels = new Uint8Array(w * h);
    let dest = 0;
    for (let y = top; y < top + h; y++) {
      let p = y * 1000 + left;
      for (let x = 0; x < w; x++, p++) {
        const k = p * 4;
        const colour = index(previous[k], previous[k + 1], previous[k + 2]);
        pixels[dest++] = frames && indices[p] === colour ? 255 : colour;
        indices[p] = colour;
      }
    }
    writeRegion(encoder, pixels, bounds, time - since, frames ? undefined : palette);
    frames++;
    if (frames === 1) firstSize = encoder.bytesView().length;
    if (encoder.bytesView().length >= MAX_BYTES) {
      for (const asset of assets) asset.at(0, period);
      return draw().toBuffer('image/png');
    }
    if (done) break;
    const [x, y, width, height] = area;
    for (let row = y; row < y + height; row++) {
      const start = (row * 1000 + x) * 4;
      const source = ((row - region[1]) * region[2] + x - region[0]) * 4;
      next.copy(previous, start, source, source + width * 4);
    }
    bounds = area;
    since = time;
  }
  encoder.finish();
  return encoder.bytesView();
}
