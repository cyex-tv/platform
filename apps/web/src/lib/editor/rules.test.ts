import { describe, expect, it } from 'vitest';
import { EDITOR_LIMITS, allPass, checkRules, editorLimits, fixLabel, onlySizePending, ratioText, shapeOk, visibleRules } from './rules';
import { chunks, isWebp, muxAnimation, readAnimation, stillWebp } from './riff';

const ok = { width: 112, height: 112, frames: 20, shortest: 40, duration: 800, size: 200_000 };
const state = (o: Partial<typeof ok>) => Object.fromEntries(checkRules({ ...ok, ...o }, EDITOR_LIMITS).map((r) => [r.id, r.state]));

describe('upload rules', () => {
  it('passes a normal emote', () => {
    const r = checkRules(ok, EDITOR_LIMITS);
    expect(allPass(r)).toBe(true);
    expect(r.find((x) => x.id === 'side')?.value).toBe('112 × 112 px');
  });

  it('lists the five rules and hides the pixel budget while it passes', () => {
    const all = checkRules(ok, EDITOR_LIMITS);
    expect(all.map((r) => r.id)).toContain('pixels'); // still checked
    expect(visibleRules(all).map((r) => r.label)).toEqual(['Size', 'Aspect ratio', 'Frames', 'Frame rate', 'File size']);
    // ... and shown if it ever fails, so a blocked upload is never unexplained.
    const over = checkRules({ ...ok, width: 1000, height: 1000, frames: 101 }, EDITOR_LIMITS);
    expect(visibleRules(over).map((r) => r.id)).toContain('pixels');
  });

  it('fails each limit with its fix', () => {
    const fixes = (o: Partial<typeof ok>) => checkRules({ ...ok, ...o }, EDITOR_LIMITS).filter((r) => r.state === 'fail').map((r) => r.fix);
    expect(fixes({ width: 1001, height: 1001 })).toEqual(['fit']);
    expect(fixes({ width: 450, height: 100 })).toEqual(['aspect']);
    expect(fixes({ width: 100, height: 801 })).toEqual(['tall']);
    expect(fixes({ frames: 1001, width: 10, height: 10 })).toEqual(['drop']);
    expect(fixes({ shortest: 19 })).toEqual(['fps']);
    expect(fixes({ width: 1000, height: 1000, frames: 101 })).toEqual(['drop']);
    expect(fixes({ size: 9 * 1024 * 1024 })).toEqual(['shrink']);
  });

  it('accepts the edges: 1000 px, 4:1, 1:8, 1000 frames, 20 ms, 8 MB', () => {
    expect(state({ width: 1000, height: 250 })).toMatchObject({ side: 'pass', aspect: 'pass' });
    expect(state({ width: 100, height: 800 }).aspect).toBe('pass');
    expect(state({ width: 125, height: 1000 }).aspect).toBe('pass');
    expect(state({ frames: 1000, width: 10, height: 10 }).frames).toBe('pass');
    expect(state({ shortest: 20 }).fps).toBe('pass');
    expect(state({ size: 8 * 1024 * 1024 }).bytes).toBe('pass');
    // a still has no frame rate
    expect(state({ frames: 1, shortest: Infinity }).fps).toBe('pass');
  });

  it('waits for the encoder before the size passes', () => {
    const r = checkRules({ ...ok, size: null }, EDITOR_LIMITS);
    expect(allPass(r)).toBe(false);
    expect(onlySizePending(r)).toBe(true);
  });

  it('reads the API numbers, the account caps first, with the built-in fallback', () => {
    expect(editorLimits(null, null)).toEqual(EDITOR_LIMITS);
    const l = editorLimits({ maxBytes: 4, maxSide: 500, maxFrames: 10, maxAspect: 3, maxFps: 50, maxTotalPixels: 50, maxDurationMs: null }, { maxBytes: 9, maxSide: 600, maxFrames: 20 });
    expect(l).toMatchObject({ maxBytes: 9, maxSide: 600, maxFrames: 20, maxAspect: 3, maxTotalPixels: 50, minDelayMs: 20, maxDurationMs: null });
    expect(editorLimits(null, { maxBytes: 1, maxSide: 1, maxFrames: 1, maxFps: 25, maxAspect: 2 })).toMatchObject({ minDelayMs: 40, maxAspect: 2 });
    expect(fixLabel('fps', l)).toBe('Limit to 50 fps');
    expect(fixLabel('aspect', l)).toBe('Crop to 3:1');
    expect(fixLabel('tall', l)).toBe('Crop to 1:8');
    expect(editorLimits(null, null).maxTall).toBe(8);
    expect(editorLimits({ maxBytes: 4, maxSide: 500, maxFrames: 10, maxTall: 2 }, null).maxTall).toBe(2);
  });
});

describe('the shape rule: between 1:8 tall and 4:1 wide', () => {
  const shape = (width: number, height: number) => checkRules({ ...ok, width, height }, EDITOR_LIMITS).find((r) => r.id === 'aspect')!;
  it('passes any stretch inside the range', () => {
    for (const [w, h] of [[112, 112], [400, 100], [100, 300], [100, 800], [137, 59], [61, 170]]) expect(shape(w, h).state).toBe('pass');
    expect(shape(100, 300).value).toBe('1:3');
    expect(shape(100, 800).value).toBe('1:8');
    expect(shape(250, 100).value).toBe('2,5:1');
    expect(shape(100, 300).limit).toBe('between 1:8 and 4:1');
  });
  it('fails taller than 1:8 and says why', () => {
    const r = shape(100, 801);
    expect(r).toMatchObject({ state: 'fail', fix: 'tall', limit: 'too tall: at most 1:8' });
    expect(shape(10, 1000).state).toBe('fail');
  });
  it('fails wider than 4:1 and says why', () => {
    expect(shape(401, 100)).toMatchObject({ state: 'fail', fix: 'aspect', limit: 'too wide (max 4:1)' });
  });
  it('shapeOk and ratioText agree with the rule', () => {
    expect(shapeOk(100, 300, EDITOR_LIMITS)).toBe(true);
    expect(shapeOk(100, 800, EDITOR_LIMITS)).toBe(true);
    expect(shapeOk(100, 801, EDITOR_LIMITS)).toBe(false);
    expect(shapeOk(400, 100, EDITOR_LIMITS)).toBe(true);
    expect(shapeOk(401, 100, EDITOR_LIMITS)).toBe(false);
    expect(ratioText(1, 1)).toBe('1:1');
  });
});

describe('webp container', () => {
  const vp8l = { id: 'VP8L', data: new Uint8Array([0x2f, 1, 2, 3, 4]) };
  it('muxes frames into an animation and reads them back', () => {
    const b = muxAnimation(30, 20, [
      { chunks: [vp8l], w: 30, h: 20, delay: 40 },
      { chunks: [vp8l], w: 30, h: 20, delay: 1234 },
    ]);
    expect(isWebp(b)).toBe(true);
    const a = readAnimation(b)!;
    expect(a).toMatchObject({ width: 30, height: 20, loops: 0 });
    expect(a.frames.map((f) => [f.delay, f.w, f.h, f.blend, f.dispose])).toEqual([
      [40, 30, 20, false, false],
      [1234, 30, 20, false, false],
    ]);
    expect([...a.frames[0].chunks[0].data]).toEqual([...vp8l.data]);
    // RIFF size: the file length minus 8
    expect(new DataView(b.buffer).getUint32(4, true)).toBe(b.length - 8);
  });

  it('makes a still from one frame, with VP8X when it has alpha', () => {
    const s = stillWebp([{ id: 'ALPH', data: new Uint8Array([1]) }, { id: 'VP8 ', data: new Uint8Array([2, 3]) }], 5, 6);
    expect(chunks(s).map((c) => c.id)).toEqual(['VP8X', 'ALPH', 'VP8 ']);
    expect(chunks(stillWebp([vp8l], 5, 6)).map((c) => c.id)).toEqual(['VP8L']);
    expect(readAnimation(s)).toBeNull();
  });
});
