// A picked picture before it is checked and sent: its type from its bytes when the system names
// none (Windows often has none for .avif), and what an AVIF says about itself in its boxes, for a
// browser that can't decode it and for the animation limits (nothing here decodes a picture).
import { MIME, sniff } from '$lib/editor/sniff';

/** The file's bytes (FileReader where a Blob has no `arrayBuffer`). */
export async function readBytes(file: Blob): Promise<Uint8Array> {
  if (typeof file.arrayBuffer === 'function') return new Uint8Array(await file.arrayBuffer());
  return new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => resolve(new Uint8Array(reader.result as ArrayBuffer));
    reader.onerror = () => reject(reader.error);
    reader.readAsArrayBuffer(file);
  });
}

export const untyped = (file: Pick<File, 'type'>) => !file.type || file.type === 'application/octet-stream';

/** `file` with the type its first bytes say, when it came without one; otherwise `file` itself. */
export async function typedPicture(file: File): Promise<File> {
  if (!untyped(file)) return file;
  try {
    const kind = sniff(await readBytes(file.slice(0, 256)));
    return kind === 'unknown' ? file : new File([file], file.name, { type: MIME[kind], lastModified: file.lastModified });
  } catch {
    return file;
  }
}

/** Size as shown, frame count and how long one run shows. A still picture is one frame of 0 ms. */
export type AvifInfo = { width: number; height: number; frames: number; durationMs: number };

type Box = { type: string; start: number; end: number };

const fourcc = (v: DataView, at: number) => String.fromCharCode(v.getUint8(at), v.getUint8(at + 1), v.getUint8(at + 2), v.getUint8(at + 3));

function boxes(v: DataView, start: number, end: number): Box[] {
  const out: Box[] = [];
  let at = start;
  while (at + 8 <= end) {
    let size = v.getUint32(at);
    const type = fourcc(v, at + 4);
    let head = 8;
    if (size === 1 && at + 16 <= end) {
      size = v.getUint32(at + 8) * 2 ** 32 + v.getUint32(at + 12);
      head = 16;
    } else if (size === 0) size = end - at;
    if (size < head) break;
    out.push({ type, start: at + head, end: Math.min(end, at + size) });
    at += size;
  }
  return out;
}

/** The boxes at the end of `path` under `from`; `meta` has 4 bytes of version before its children. */
function find(v: DataView, from: Box, path: string[]): Box[] {
  let found = [from];
  for (const type of path) found = found.flatMap((b) => boxes(v, b.start + (b.type === 'meta' ? 4 : 0), b.end).filter((x) => x.type === type));
  return found;
}

type Size = [width: number, height: number];

/**
 * A stored size as it shows, by the server's rule (`Turn` in avif_in.rs): the `clap` crop first,
 * ignored unless it is whole pixels inside the picture, then `irot` turning a quarter.
 */
function shown(v: DataView, size: Size, props: Box[]): Size {
  let [width, height] = size;
  const clap = props.find((b) => b.type === 'clap' && b.end - b.start >= 32);
  if (clap) {
    const at = (i: number) => v.getUint32(clap.start + i * 4);
    const side = (full: number, n: number, d: number, offN: number, offD: number) => {
      if (!d || !offD || !n || n % d) return 0;
      const cut = n / d;
      const left = (2 * offN + (full - cut) * offD) / (2 * offD);
      return Number.isInteger(left) && left >= 0 && left <= full - cut ? cut : 0;
    };
    const w = side(width, at(0), at(1), at(4) | 0, at(5));
    const h = side(height, at(2), at(3), at(6) | 0, at(7));
    if (w && h) [width, height] = [w, h];
  }
  const irot = props.find((b) => b.type === 'irot');
  return irot && v.getUint8(irot.start) & 1 ? [height, width] : [width, height];
}

/** The still picture's size: the properties of the primary item (for a grid, the whole grid). */
function stillSize(v: DataView, meta: Box): Size | null {
  const [pitm] = find(v, meta, ['pitm']);
  const [ipco] = find(v, meta, ['iprp', 'ipco']);
  if (!pitm || !ipco) return null;
  const id = v.getUint8(pitm.start) ? v.getUint32(pitm.start + 4) : v.getUint16(pitm.start + 4);
  const all = boxes(v, ipco.start, ipco.end);
  for (const ipma of find(v, meta, ['iprp', 'ipma'])) {
    const version = v.getUint8(ipma.start);
    const wide = v.getUint8(ipma.start + 3) & 1;
    let at = ipma.start + 8;
    for (let left = v.getUint32(ipma.start + 4); left > 0 && at < ipma.end; left--) {
      const item = version ? v.getUint32(at) : v.getUint16(at);
      at += version ? 4 : 2;
      const count = v.getUint8(at++);
      const props: Box[] = [];
      for (let i = 0; i < count; i++, at += wide ? 2 : 1) {
        const prop = all[(wide ? v.getUint16(at) & 0x7fff : v.getUint8(at) & 0x7f) - 1];
        if (item === id && prop) props.push(prop);
      }
      const ispe = props.find((b) => b.type === 'ispe');
      if (ispe) return shown(v, [v.getUint32(ispe.start + 4), v.getUint32(ispe.start + 8)], props);
    }
  }
  return null;
}

/** The colour track of an animation: the size its `av01` entry says, its frames and run time. */
function movie(v: DataView, root: Box): AvifInfo | null {
  for (const trak of find(v, root, ['moov', 'trak'])) {
    const [hdlr] = find(v, trak, ['mdia', 'hdlr']);
    const [mdhd] = find(v, trak, ['mdia', 'mdhd']);
    const [stbl] = find(v, trak, ['mdia', 'minf', 'stbl']);
    // A second track carries the alpha (`auxv`).
    if (!hdlr || !mdhd || !stbl || fourcc(v, hdlr.start + 8) === 'auxv') continue;
    const [stts] = find(v, stbl, ['stts']);
    const [stsd] = find(v, stbl, ['stsd']);
    const [entry] = stsd ? boxes(v, stsd.start + 8, stsd.end) : [];
    if (!stts || !entry) return null;
    // A visual sample entry is 78 bytes, its size at 24; its own boxes (`clap`, `irot`) follow.
    const stored: Size = [v.getUint16(entry.start + 24), v.getUint16(entry.start + 26)];
    const [width, height] = shown(v, stored, boxes(v, entry.start + 78, entry.end));
    const scale = v.getUint32(mdhd.start + (v.getUint8(mdhd.start) === 1 ? 20 : 12));
    const at = (ticks: number) => (scale ? Math.round((ticks * 1000) / scale) : 0);
    let frames = 0;
    let ticks = 0;
    let durationMs = 0;
    const entries = Math.min(v.getUint32(stts.start + 4), Math.floor((stts.end - stts.start - 8) / 8));
    for (let i = 0; i < entries; i++) {
      const n = v.getUint32(stts.start + 8 + i * 8);
      const delta = v.getUint32(stts.start + 12 + i * 8);
      // Each frame from its rounded start to its rounded end, as the server counts; under 20 ms
      // shows for 100 ms. (Past 10.000 frames the file is refused whatever it sums to.)
      for (let k = 0; k < n && frames + k < 10_000; k++, ticks += delta) {
        const ms = at(ticks + delta) - at(ticks);
        durationMs += ms < 20 ? 100 : ms;
      }
      frames += n;
    }
    return { width, height, frames, durationMs: frames > 1 ? durationMs : 0 };
  }
  return null;
}

/**
 * Null when the bytes aren't an AVIF this reads; the server has the last word either way. A file
 * with both a still and an animation is the still when its main brand is `avif`, as the server
 * and browsers take it.
 */
export function avifInfo(bytes: Uint8Array): AvifInfo | null {
  if (sniff(bytes) !== 'avif') return null;
  try {
    const v = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
    const root: Box = { type: '', start: 0, end: bytes.length };
    const [meta] = find(v, root, ['meta']);
    let info = meta && fourcc(v, 8) === 'avif' ? null : movie(v, root);
    if (!info && meta) {
      const size = stillSize(v, meta);
      if (size) info = { width: size[0], height: size[1], frames: 1, durationMs: 0 };
    }
    return info?.width && info.height ? info : null;
  } catch {
    return null;
  }
}
