import { it, expect } from 'vitest';
import sharp from 'sharp';
import { source, decode } from '../cards/media.mjs';
import { compose, periodOf } from '../cards/render.mjs';

it('accepts only approved CDN paths and avatar hosts', () => {
  const cdn = 'https://cdn.cyex.tv';
  const file = cdn + '/emotes/' + 'a'.repeat(64) + '/4x.webp';
  expect(source(file, cdn, false)?.href).toBe(file);
  expect(source(cdn + '/not-an-asset', cdn, true)).toBeNull();
  expect(source('https://files.kick.com.example.org/user.png', cdn, true)).toBeNull();
  expect(source('https://files.kick.com/avatar.png', cdn, false)).toBeNull();
  expect(source('http://localhost/anything', cdn, true)).toBeNull();
  expect(source('https://static-cdn.jtvnw.net/avatar.png', cdn, true)?.hostname).toBe('static-cdn.jtvnw.net');
});

it('keeps the badge and paint at native speed within a four second loop', () => {
  expect(periodOf([{ duration: 0 }, { duration: 2000 }, { duration: 3200 }])).toBe(4000);
  expect(periodOf([{ duration: 23000 }])).toBe(8000);
});

it('renders a static card and preserves wide animation frames', async () => {
  const profile = { kind: 'profile', roles: [], links: [], name: 'User', total: '5' };
  const png = await compose(profile, {});
  expect(await sharp(png).metadata()).toMatchObject({ format: 'png', width: 1000, height: 500 });
  const red = Buffer.from([240, 10, 10, 255]);
  const green = Buffer.from([10, 240, 10, 255]);
  const webp = await sharp(Buffer.concat([Buffer.alloc(1200, red), Buffer.alloc(1200, green)]),
    { raw: { width: 30, height: 20, channels: 4, pageHeight: 10 } }).webp({ delay: [240, 240], lossless: true }).toBuffer();
  const gif = await compose({ kind: 'emote', name: 'Wave', uploaded: '2026/12/21', total: '1', tags: [], flags: ['Unlisted'] },
    { image: await decode(webp, 512) });
  expect(await sharp(gif).metadata()).toMatchObject({ format: 'gif', pages: 2, delay: [240, 240] });
  for (const page of [0, 1]) {
    const pixel = await sharp(gif, { page }).extract({ left: 700, top: 190, width: 1, height: 1 }).raw().toBuffer();
    expect(pixel[page]).toBeGreaterThan(200);
    expect(pixel[1 - page]).toBeLessThan(40);
  }
});

it('renders a paint sample above the username in sync with its texture', async () => {
  const frames = Buffer.concat([Buffer.alloc(4096, Buffer.from([255, 0, 0, 255])), Buffer.alloc(4096, Buffer.from([0, 255, 0, 255]))]);
  const webp = await sharp(frames, { raw: { width: 32, height: 64, channels: 4, pageHeight: 32 } })
    .webp({ delay: [240, 240], lossless: true }).toBuffer();
  const gif = await compose({ kind: 'profile', roles: [], links: [], name: 'Moon', total: '1', paint: { name: 'Aurora' } },
    { texture: await decode(webp, 512) });
  for (const page of [0, 1]) {
    const pixel = await sharp(gif, { page }).extract({ left: 295, top: 148, width: 1, height: 1 }).raw().toBuffer();
    expect(pixel[page]).toBeGreaterThan(100);
    expect(pixel[1 - page]).toBeLessThan(40);
  }
});

async function alternating(count, delay) {
  const frames = Array.from({ length: count }, (_, i) =>
    Buffer.alloc(16 * 16 * 4, Buffer.from(i % 2 ? [0, 255, 0, 255] : [255, 0, 0, 255])));
  const bytes = await sharp(Buffer.concat(frames), { raw: { width: 16, height: 16 * count, channels: 4, pageHeight: 16 } })
    .webp({ delay, lossless: true }).toBuffer();
  return decode(bytes, 72);
}

it('keeps 20 ms badge frames, including the final frame, in the right place', async () => {
  const badge = await alternating(50, Array(50).fill(20));
  const gif = await compose({ kind: 'profile', name: 'Test', roles: [], links: [], total: '1' }, { badge });
  const meta = await sharp(gif).metadata();
  expect(meta.delay).toEqual(Array(50).fill(20));
  expect(gif.byteLength).toBeLessThan(300_000);
  for (const page of [0, 1, 49]) {
    const pixel = await sharp(gif, { page }).extract({ left: 310, top: 225, width: 1, height: 1 }).raw().toBuffer();
    expect(pixel[page % 2]).toBeGreaterThan(200);
    expect(pixel[1 - page % 2]).toBeLessThan(40);
  }
});

it('preserves irregular holds and the loop length when reducing a long animation', async () => {
  const card = { kind: 'profile', name: 'Test', roles: [], links: [], total: '1' };
  const delays = [1200, 20, 50, 30];
  const gif = await compose(card, { badge: await alternating(4, delays) });
  expect((await sharp(gif).metadata()).delay).toEqual(delays);
  const long = await compose(card, { badge: await alternating(180, Array(180).fill(20)) });
  const meta = await sharp(long).metadata();
  expect(meta.pages).toBeGreaterThan(1);
  expect(meta.pages).toBeLessThanOrEqual(120);
  expect(Math.min(...meta.delay)).toBeGreaterThanOrEqual(20);
  expect(meta.delay.reduce((sum, ms) => sum + ms, 0)).toBe(3600);
});

it('updates both moving layers without overwriting the static card or leaving stale pixels', async () => {
  const gif = await compose({ kind: 'profile', name: 'Test', roles: [], links: [], total: '1', paint: { name: 'Leaf' } }, {
    badge: await alternating(4, [20, 20, 20, 20]),
    texture: await alternating(2, [40, 40]),
  });
  expect((await sharp(gif).metadata()).delay).toEqual([20, 20, 20, 20]);
  let corner;
  for (let page = 0; page < 4; page++) {
    const data = await sharp(gif, { page }).ensureAlpha().raw().toBuffer();
    const pixel = (x, y) => data.subarray((y * 1000 + x) * 4, (y * 1000 + x) * 4 + 4);
    expect(pixel(310, 246)[page % 2]).toBeGreaterThan(200);
    expect(pixel(295, 148)[Math.floor(page / 2)]).toBeGreaterThan(100);
    corner ??= pixel(20, 20);
    expect(pixel(20, 20)).toEqual(corner);
  }
});
