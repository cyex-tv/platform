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
function changed(a, b) {
  if (!a) return [0, 0, 1000, 500];
  let left = 1000, right = 0, top = 500, bottom = 0;
  for (let y = 0; y < 500; y++) {
    const start = y * 4000;
    if (!a.compare(b, start, start + 4000, start, start + 4000)) continue;
    top = Math.min(y, top);
    bottom = y;
    for (let x = 0; x < left; x++) {
      if (a.readUInt32LE(start + x * 4) !== b.readUInt32LE(start + x * 4)) { left = x; break; }
    }
    for (let x = 999; x > right; x--) {
      if (a.readUInt32LE(start + x * 4) !== b.readUInt32LE(start + x * 4)) { right = x; break; }
    }
  }
  return top === 500 ? null : [left, top, right - left + 1, bottom - top + 1];
}

export async function compose(card, media) {
  const assets = Object.values(media);
  const period = periodOf(assets);
  for (const asset of assets) asset.at(0, period);
  const draw = await layout(card, media);
  const first = draw();
  if (!period) return first.toBuffer('image/png');
  const encoder = gifenc.GIFEncoder();
  // Sample across the loop once. A single palette avoids flicker and keeps the logo
  // and portraits legible even when the emote changes colour.
  const samples = new Uint8Array(4 * 50000 * 5);
  for (let i = 0; i < 5; i++) {
    for (const asset of assets) asset.at(period * i / 5, period);
    const frame = draw().data();
    for (let j = 0; j < 50000; j++) samples.set(frame.subarray(j * 40, j * 40 + 4), (i * 50000 + j) * 4);
  }
  const palette = gifenc.quantize(samples, 255);
  while (palette.length < 255) palette.push(palette[0]);
  // Index 255 is reserved for unchanged pixels.
  for (const asset of assets) asset.at(0, period);
  const previous = Buffer.from(draw().data());
  const indices = new Uint8Array(500000);
  let bounds = changed(null, previous);
  let since = 0;
  const step = Math.max(80, Math.ceil(period / 600) * 10);
  for (let time = step; time < period + step; time += step) {
    // Let Node release native frame buffers before allocating the next one.
    await new Promise(resolve => setImmediate(resolve));
    const done = time >= period - 20;
    let dirty = false;
    if (!done) for (const asset of assets) if (asset.at(time, period)) dirty = true;
    if (!done && !dirty) continue;
    const next = done ? null : draw().data();
    const area = done ? null : changed(previous, next);
    if (!done && !area) continue;
    const [left, top, w, h] = bounds;
    const pixels = Buffer.allocUnsafeSlow(w * h * 4);
    for (let y = 0; y < h; y++) {
      const start = ((top + y) * 1000 + left) * 4;
      previous.copy(pixels, y * w * 4, start, start + w * 4);
    }
    const region = gifenc.applyPalette(pixels, palette);
    indices.fill(255);
    for (let y = 0; y < h; y++) indices.set(region.subarray(y * w, y * w + w), (top + y) * 1000 + left);
    encoder.writeFrame(indices, 1000, 500, {
      palette: since === 0 ? palette : undefined, dispose: 1, delay: (done ? period : time) - since,
      transparent: true, transparentIndex: 255,
    });
    if (encoder.bytesView().length > 3_000_000) {
      for (const asset of assets) asset.at(0, period);
      return draw().toBuffer('image/png');
    }
    if (done) break;
    next.copy(previous);
    bounds = area;
    since = time;
  }
  encoder.finish();
  return encoder.bytesView();
}
