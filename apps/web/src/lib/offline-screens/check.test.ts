// What the browser refuses before an upload, and how the facts read.
import { describe, expect, it } from 'vitest';
import { animationMs, factsLine, factsProblem, failureText, fileFor, fileProblem, limitsLine, probe, typeOf, type Limits } from './check';

const limits: Limits = {
  maxBytes: 100 * 1024 * 1024, minDurationMs: 1000, maxDurationMs: 15_000, minWidth: 1280, minHeight: 720, maxWidth: 3840, maxHeight: 2160,
  formats: ['video/mp4', 'video/quicktime', 'video/webm', 'image/gif', 'image/png', 'image/webp', 'image/jpeg'],
};
const f = (name: string, type = '', size = 10) => ({ name, type, size });

describe('offline screen files', () => {
  it('reads the type, by the ending when the browser has none', () => {
    expect(typeOf(f('a.mp4', 'video/mp4'))).toBe('video/mp4');
    expect(typeOf(f('a.MOV'))).toBe('video/quicktime');
    expect(typeOf(f('a.apng', 'image/apng'))).toBe('image/png');
    expect(typeOf(f('a.mp4', 'text/html'))).toBeNull();
    expect(typeOf(f('a'))).toBeNull();
  });

  it('refuses a wrong type, an empty file and one over 100 MB', () => {
    expect(fileProblem(f('a.avi', 'video/x-msvideo'), limits)).toMatch(/^Use an MP4/);
    expect(fileProblem(f('a.mp4', 'video/mp4', 0), limits)).toBe('That file is empty.');
    expect(fileProblem(f('a.mp4', 'video/mp4', limits.maxBytes), limits)).toBeNull();
    expect(fileProblem(f('a.mp4', 'video/mp4', limits.maxBytes + 1), limits)).toBe('That file is over 100 MB. Use a smaller one.');
  });

  it('holds the length to 1 to 15 seconds, with half a second to spare', () => {
    const at = (durationMs: number | null) => factsProblem({ width: 1920, height: 1080, durationMs }, limits);
    expect(at(999)).toMatch(/needs at least 1 s/);
    expect(at(1000)).toBeNull();
    expect(at(15_500)).toBeNull();
    expect(at(15_600)).toBe('That clip is 15,6 s long. The most is 15 s.');
    expect(at(null)).toBeNull();
  });

  it('holds the size to 1280×720 up to 4K, either way round', () => {
    const at = (width: number | null, height: number | null) => factsProblem({ width, height, durationMs: null }, limits);
    expect(at(1280, 720)).toBeNull();
    expect(at(720, 1280)).toBeNull();
    expect(at(1279, 720)).toMatch(/at least 1280×720/);
    expect(at(3840, 2160)).toBeNull();
    expect(at(4096, 2160)).toMatch(/The most is 3840×2160/);
    expect(at(null, null)).toBeNull();
  });

  it('measures an animated GIF, and says nothing for a still or a broken file', () => {
    const head = [0x47, 0x49, 0x46, 0x38, 0x39, 0x61, 1, 0, 1, 0, 0, 0, 0];
    const frame = (cs: number) => [0x21, 0xf9, 4, 0, cs, 0, 0, 0, 0x2c, 0, 0, 0, 0, 1, 0, 1, 0, 0, 2, 1, 0, 0];
    expect(animationMs(new Uint8Array([...head, ...frame(50), ...frame(70), 0x3b]))).toBe(1200);
    // A frame without a time is shown for 0,1 s.
    expect(animationMs(new Uint8Array([...head, ...frame(0), ...frame(70), 0x3b]))).toBe(800);
    expect(animationMs(new Uint8Array([...head, ...frame(50), 0x3b]))).toBeNull();
    expect(animationMs(new Uint8Array([0x89, 0x50, 1]))).toBeNull();
    expect(animationMs(new Uint8Array())).toBeNull();
  });

  it('lets a video this browser can’t open through to the server', async () => {
    const v = { onerror: null as null | (() => void), onloadedmetadata: null, removeAttribute() {}, load() {}, set src(_: string) { queueMicrotask(() => this.onerror?.()); } };
    const doc = globalThis.document;
    globalThis.document = { createElement: () => v } as never;
    try {
      expect(await probe(new File(['x'], 'a.mov', { type: 'video/quicktime' }), 'blob:x')).toEqual({ width: null, height: null, durationMs: null });
    } finally {
      globalThis.document = doc;
    }
  });

  it('words the rules, the facts and the server’s refusals', () => {
    expect(limitsLine(limits)).toBe('MP4, MOV, WebM, GIF, PNG, WebP or JPEG, up to 100 MB. 1 to 15 seconds, 1280×720 to 3840×2160. Sound is removed.');
    expect(factsLine({ width: 1920, height: 1080, durationMs: 3700, animated: true })).toBe('1920×1080 · 3,7 s');
    expect(factsLine({ width: 1920, height: 1080, durationMs: null, animated: false })).toBe('1920×1080 · still');
    expect(failureText({ errorCode: 'blocked' })).toMatch(/Staff removed this file/);
    expect(failureText({ errorCode: 'new_code', error: 'From the server.' })).toBe('From the server.');
    expect(failureText({})).toMatch(/Try another one/);
  });

  it('plays the smallest file that is sharp enough', () => {
    const files = [{ height: 1080 }, { height: 720 }];
    expect(fileFor(files, 500)?.height).toBe(720);
    expect(fileFor(files, 900)?.height).toBe(1080);
    expect(fileFor(files, 2000)?.height).toBe(1080);
    expect(fileFor([], 500)).toBeNull();
  });
});
