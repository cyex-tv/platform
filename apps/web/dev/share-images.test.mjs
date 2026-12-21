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
