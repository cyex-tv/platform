// What an offline screen file may be (ADR 0093), checked in the browser before any byte is sent, so a
// file that can't work is refused at once. The server checks everything again: whatever can't be read
// here (a codec this browser doesn't play) is let through. Pure apart from `probe`.
import { chunks, isWebp } from '$lib/editor/riff';

export type Limits = {
  maxBytes: number;
  minDurationMs: number;
  maxDurationMs: number;
  minWidth: number;
  minHeight: number;
  maxWidth: number;
  maxHeight: number;
  formats: readonly string[];
};
export type Facts = { width: number | null; height: number | null; durationMs: number | null };

/** What the file picker offers. */
export const ACCEPT = 'video/mp4,video/quicktime,video/webm,image/gif,image/png,image/apng,image/webp,image/jpeg,.mp4,.m4v,.mov,.webm,.gif,.png,.apng,.webp,.jpg,.jpeg';

/** Anything up to this much over the longest length still passes: the server cuts it at the limit. */
export const LENGTH_SLACK_MS = 500;

const BY_NAME: Record<string, string> = {
  mp4: 'video/mp4', m4v: 'video/mp4', mov: 'video/quicktime', webm: 'video/webm', gif: 'image/gif',
  png: 'image/png', apng: 'image/png', webp: 'image/webp', jpg: 'image/jpeg', jpeg: 'image/jpeg',
};
const ALIAS: Record<string, string> = { 'image/apng': 'image/png', 'video/x-m4v': 'video/mp4', 'image/jpg': 'image/jpeg' };

/** The type an upload declares: the browser's own, or by the file's ending when it has none. Null: not one we take. */
export function typeOf(file: Pick<File, 'type' | 'name'>): string | null {
  const own = file.type.toLowerCase().split(';')[0].trim();
  const type = ALIAS[own] ?? own;
  if (Object.values(BY_NAME).includes(type)) return type;
  if (type && type !== 'application/octet-stream') return null;
  return BY_NAME[/\.([a-z0-9]+)$/i.exec(file.name)?.[1].toLowerCase() ?? ''] ?? null;
}

const mb = (n: number) => `${Math.round(n / (1024 * 1024))} MB`;
/** `1500` as `1,5 s`, `15000` as `15 s`. */
export const seconds = (ms: number) => `${(Math.round(ms / 100) / 10).toString().replace('.', ',')} s`;
/** `1920` and `1080` as `1920×1080`. */
export const size = (w: number, h: number) => `${w}×${h}`;

/** Why a file is refused before it is even read, or null. */
export function fileProblem(file: Pick<File, 'type' | 'name' | 'size'>, limits: Limits): string | null {
  const type = typeOf(file);
  if (!type || !limits.formats.includes(type)) return 'Use an MP4, MOV, WebM, GIF, PNG, WebP or JPEG file.';
  if (file.size < 1) return 'That file is empty.';
  if (file.size > limits.maxBytes) return `That file is over ${mb(limits.maxBytes)}. Use a smaller one.`;
  return null;
}

/** Why what the file holds is refused, or null. Whatever couldn't be read is left to the server. */
export function factsProblem(f: Facts, limits: Limits): string | null {
  if (f.durationMs !== null) {
    if (f.durationMs < limits.minDurationMs) return `That clip is ${seconds(f.durationMs)} long. It needs at least ${seconds(limits.minDurationMs)}.`;
    if (f.durationMs > limits.maxDurationMs + LENGTH_SLACK_MS) return `That clip is ${seconds(f.durationMs)} long. The most is ${seconds(limits.maxDurationMs)}.`;
  }
  if (f.width && f.height) {
    // Either way round: the long side against the width, the short one against the height.
    const long = Math.max(f.width, f.height);
    const short = Math.min(f.width, f.height);
    if (long < limits.minWidth || short < limits.minHeight) return `That file is ${size(f.width, f.height)}. It needs at least ${size(limits.minWidth, limits.minHeight)}.`;
    if (long > limits.maxWidth || short > limits.maxHeight) return `That file is ${size(f.width, f.height)}. The most is ${size(limits.maxWidth, limits.maxHeight)}.`;
  }
  return null;
}

/** The one line of rules under the preview. */
export function limitsLine(l: Limits): string {
  return `MP4, MOV, WebM, GIF, PNG, WebP or JPEG, up to ${mb(l.maxBytes)}. ${l.minDurationMs / 1000} to ${l.maxDurationMs / 1000} seconds, ${size(l.minWidth, l.minHeight)} to ${size(l.maxWidth, l.maxHeight)}. Sound is removed.`;
}

/** A frame that asks for (almost) no time is shown for 0,1 s, as browsers and the converter do. */
const frameMs = (ms: number) => (ms < 20 ? 100 : ms);

/** How long an animated GIF, PNG or WebP runs, or null for a still or a file that can't be read. */
export function animationMs(b: Uint8Array): number | null {
  const view = new DataView(b.buffer, b.byteOffset, b.byteLength);
  let frames = 0;
  let total = 0;
  const add = (ms: number) => {
    frames += 1;
    total += frameMs(ms);
  };
  try {
    if (b[0] === 0x47 && b[1] === 0x49 && b[2] === 0x46) {
      let delay = 0;
      const table = (flags: number) => (flags & 0x80 ? 3 * 2 ** ((flags & 7) + 1) : 0);
      const skipBlocks = (from: number) => {
        let p = from;
        while (b[p]) p += b[p] + 1;
        return p + 1;
      };
      let at = 13 + table(b[10]);
      while (at < b.length && b[at] !== 0x3b) {
        if (b[at] === 0x21) {
          if (b[at + 1] === 0xf9) delay = view.getUint16(at + 4, true) * 10;
          at = skipBlocks(at + 2);
        } else if (b[at] === 0x2c) {
          add(delay);
          delay = 0;
          at = skipBlocks(at + 10 + table(b[at + 9]) + 1);
        } else break;
      }
    } else if (b[0] === 0x89 && b[1] === 0x50) {
      let at = 8;
      while (at + 12 <= b.length) {
        const len = view.getUint32(at);
        // An APNG's frame control chunk (fcTL): its delay is a fraction of a second.
        if (view.getUint32(at + 4) === 0x6663544c) add((view.getUint16(at + 28) / (view.getUint16(at + 30) || 100)) * 1000);
        at += len + 12;
      }
    } else if (isWebp(b)) {
      for (const c of chunks(b)) if (c.id === 'ANMF' && c.data.length >= 16) add(c.data[12] | (c.data[13] << 8) | (c.data[14] << 16));
    }
  } catch {
    return null;
  }
  return frames > 1 ? total : null;
}

/** A file's size and length as this browser reads them; null for what it can't. Never throws. */
export async function probe(file: File, url: string): Promise<Facts> {
  if (typeOf(file)?.startsWith('video/')) return probeVideo(url);
  const [dims, durationMs] = await Promise.all([probeImage(url), file.arrayBuffer().then((a) => animationMs(new Uint8Array(a)), () => null)]);
  return { ...dims, durationMs };
}

const PROBE_MS = 8_000;

function probeVideo(url: string): Promise<Facts> {
  return new Promise((resolve) => {
    const v = document.createElement('video');
    const end = (f: Facts) => {
      clearTimeout(timer);
      v.onloadedmetadata = v.onerror = null;
      v.removeAttribute('src');
      v.load();
      resolve(f);
    };
    const none: Facts = { width: null, height: null, durationMs: null };
    const timer = setTimeout(() => end(none), PROBE_MS);
    v.preload = 'metadata';
    v.muted = true;
    // A recording may not know its own length (Infinity): the server measures that one.
    v.onloadedmetadata = () => end({ width: v.videoWidth || null, height: v.videoHeight || null, durationMs: Number.isFinite(v.duration) ? Math.round(v.duration * 1000) : null });
    v.onerror = () => end(none);
    v.src = url;
  });
}

function probeImage(url: string): Promise<Pick<Facts, 'width' | 'height'>> {
  return new Promise((resolve) => {
    const img = new Image();
    img.onload = () => resolve({ width: img.naturalWidth || null, height: img.naturalHeight || null });
    img.onerror = () => resolve({ width: null, height: null });
    img.src = url;
  });
}

const REASONS: Record<string, string> = {
  unsupported_format: 'That kind of file doesn’t work. Use an MP4, MOV, WebM, GIF, PNG, WebP or JPEG.',
  too_large: 'That file is too large.',
  too_short: 'That clip is shorter than 1 second.',
  too_long: 'That clip is longer than 15 seconds.',
  too_small: 'That file is smaller than 1280×720.',
  too_big: 'That file is larger than 3840×2160.',
  blocked: 'Staff removed this file before, so it can’t be used again.',
  unreadable: 'That file can’t be read. It may be damaged.',
  convert_failed: 'Something went wrong while converting. Try again, or use another file.',
  restricted: 'Staff stopped your uploads.',
};

/** Why an upload failed on the server, in one short sentence. */
export const failureText = (s: { errorCode?: string | null; error?: string | null }): string =>
  (s.errorCode && REASONS[s.errorCode]) || s.error || 'That file couldn’t be used. Try another one.';

const BUSY = ['UPLOADING', 'CHECKING', 'CONVERTING'];
/** On its way: the server is still waiting for it or working on it. */
export const inProgress = (s: { state: string }): boolean => BUSY.includes(s.state);

/** `1920×1080 · 8 s`, or `1920×1080 · still` for a picture. */
export function factsLine(s: { width?: number | null; height?: number | null; durationMs?: number | null; animated: boolean }): string {
  const parts: string[] = [];
  if (s.width && s.height) parts.push(size(s.width, s.height));
  if (!s.animated) parts.push('still');
  else if (s.durationMs) parts.push(seconds(s.durationMs));
  return parts.join(' · ');
}

/** The smallest file that covers `px` physical pixels of height, else the largest there is. */
export function fileFor<F extends { height: number }>(files: readonly F[], px: number): F | null {
  const up = [...files].sort((a, b) => a.height - b.height);
  return up.find((f) => f.height >= px) ?? up.at(-1) ?? null;
}
