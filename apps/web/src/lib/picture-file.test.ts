// @vitest-environment node
// The AVIF reading against real files (the media crate's test set, see its make.py).
import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';
import { animationOf } from './cosmetics/upload';
import { avifInfo, typedPicture } from './picture-file';

const sample = (name: string) => new Uint8Array(readFileSync(new URL(`../../../../crates/media/tests/avif/${name}.avif`, import.meta.url)));

// Boxes written by hand, for what the samples don't hold.
const u32 = (...n: number[]) => n.flatMap((x) => [x >>> 24, (x >> 16) & 255, (x >> 8) & 255, x & 255]);
const u16 = (...n: number[]) => n.flatMap((x) => [x >> 8, x & 255]);
const text = (s: string) => [...s].map((c) => c.charCodeAt(0));
const box = (type: string, ...body: number[][]): number[] => {
  const inner = body.flat();
  return [...u32(inner.length + 8), ...text(type), ...inner];
};
const file = (brand: string, ...rest: number[][]) => new Uint8Array([...box('ftyp', text(brand), u32(0), text('avifavis')), ...rest.flat()]);
const meta = (w: number, h: number, ...more: number[][]) =>
  box(
    'meta',
    u32(0),
    box('pitm', u32(0), u16(1)),
    box('iprp', box('ipco', box('ispe', u32(0, w, h)), ...more), box('ipma', u32(0, 1), u16(1), [1 + more.length, 1, ...more.map((_, i) => i + 2)])),
  );
const clap = (w: number, h: number, x: number) => box('clap', u32(w, 1, h, 1, x, 1, 0, 1));
const movie = (w: number, h: number, frames: number, ms: number) => {
  const entry = box('av01', Array(24).fill(0), u16(w, h), Array(50).fill(0));
  const stbl = box('stbl', box('stsd', u32(0, 1), entry), box('stts', u32(0, 1, frames, ms)));
  return box('moov', box('trak', box('mdia', box('mdhd', u32(0, 0, 0, 1000, frames * ms)), box('hdlr', u32(0, 0), text('pict')), box('minf', stbl))));
};

describe('AVIF files', () => {
  it.each([
    ['still-420-limited', 1, 0],
    ['anim', 6, 600],
    ['anim-alpha', 6, 600],
    ['anim-vfr', 5, 890],
    ['anim-inter', 12, 1200],
    ['square-anim-72', 4, 400],
  ])('reads %s: %i frames over %i ms', (name, frames, durationMs) => {
    const info = avifInfo(sample(name))!;
    expect(info).toMatchObject({ frames, durationMs });
    expect(info.width).toBeGreaterThan(0);
    expect(animationOf(sample(name))).toEqual(frames > 1 ? { frames, durationMs } : null);
  });

  it('reads the size', () => {
    expect(avifInfo(sample('square-anim-72'))).toMatchObject({ width: 72, height: 72 });
    expect(avifInfo(sample('odd-33x65-420'))).toMatchObject({ width: 33, height: 65 });
    // A grid: the whole picture, not one tile of it.
    const grid = avifInfo(sample('grid-2x2'))!;
    const png = readFileSync(new URL('../../../../crates/media/tests/avif/grid-2x2.png', import.meta.url));
    expect([grid.width, grid.height]).toEqual([png.readUInt32BE(16), png.readUInt32BE(20)]);
  });

  it.each(['irot-90', 'irot-180', 'irot-270', 'irot-imir', 'imir-0', 'grid-2x2'])('reads %s at the size it shows, as the server', (name) => {
    const png = readFileSync(new URL(`../../../../crates/media/tests/avif/${name}.png`, import.meta.url));
    const { width, height } = avifInfo(sample(name))!;
    expect([width, height]).toEqual([png.readUInt32BE(16), png.readUInt32BE(20)]);
  });

  it('cuts by the crop box, then turns; a crop that leaves the picture is ignored', () => {
    expect(avifInfo(file('avif', meta(64, 48, clap(32, 48, 16))))).toMatchObject({ width: 32, height: 48 });
    expect(avifInfo(file('avif', meta(64, 48, clap(32, 48, 16), box('irot', [1]))))).toMatchObject({ width: 48, height: 32 });
    expect(avifInfo(file('avif', meta(64, 48, clap(32, 48, 17))))).toMatchObject({ width: 64, height: 48 });
  });

  // The server's rule (avif_in.rs): a still and an animation in one file go by the main brand.
  it('takes the still of a file that has both only when its main brand is avif', () => {
    const both = (brand: string) => avifInfo(file(brand, meta(20, 10), movie(64, 48, 6, 100)));
    expect(both('avif')).toEqual({ width: 20, height: 10, frames: 1, durationMs: 0 });
    for (const brand of ['avis', 'mif1', 'msf1']) expect(both(brand)).toEqual({ width: 64, height: 48, frames: 6, durationMs: 600 });
    expect(animationOf(file('avif', meta(20, 10), movie(64, 48, 600, 100)))).toBeNull();
  });

  it('gives nothing for a cut or foreign file', () => {
    expect(avifInfo(sample('anim').slice(0, 40))).toBeNull();
    expect(avifInfo(new Uint8Array(64))).toBeNull();
  });

  it('types a file that came without one from its bytes', async () => {
    const named = await typedPicture(new File([sample('anim')], 'cat.avif', { lastModified: 7 }));
    expect([named.type, named.name, named.lastModified]).toEqual(['image/avif', 'cat.avif', 7]);
    const text = new File(['hello there, plain text'], 'notes.txt');
    expect(await typedPicture(text)).toBe(text);
    const typed = new File([sample('anim')], 'x.png', { type: 'image/png' });
    expect(await typedPicture(typed)).toBe(typed);
  });
});
