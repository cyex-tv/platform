// The paint generator's history as it is kept on cyex.tv (per account, `paintStudioHistory`), so
// generated paints survive a reload, another browser and a redeploy. Each entry keeps the whole
// generated paint, not only its seed: a later version of the generator may make another paint
// from the same seed, and a kept paint must stay the one that was liked.
import type { Generated } from './generator';

export type KeptEntry = { g: Generated; locked: boolean };

/** What the API keeps (256 KB); a little under it, for the JSON around the entries. */
export const KEPT_BYTES = 250 * 1024;
/** What the API keeps per account. */
export const KEPT_MAX = 200;

const isObj = (v: unknown): v is Record<string, unknown> => !!v && typeof v === 'object' && !Array.isArray(v);

function validGenerated(g: unknown): g is Generated {
  if (!isObj(g) || !Number.isInteger(g.seed) || !isObj(g.settings)) return false;
  if (g.type === 'static') return isObj(g.look) && Array.isArray(g.look.stops) && Array.isArray(g.look.shadows);
  if (g.type === 'animated') return isObj(g.doc) && Array.isArray(g.doc.layers) && typeof g.colour === 'string';
  return false;
}

/** The kept history as JSON, newest first. Over the size, the oldest unlocked entries go first, then the oldest locked ones. */
export function encodeHistory(entries: KeptEntry[]): string {
  let list = entries.slice(0, KEPT_MAX).map((e) => ({ g: e.g, locked: e.locked }));
  const size = (l: typeof list) => new TextEncoder().encode(JSON.stringify(l)).length;
  while (list.length && size(list) > KEPT_BYTES) {
    let drop = -1;
    for (let i = list.length - 1; i >= 0; i--) if (!list[i].locked) { drop = i; break; }
    list = list.filter((_, i) => i !== (drop >= 0 ? drop : list.length - 1));
  }
  return JSON.stringify(list);
}

/** The kept history from JSON; entries it can't read (an older or broken shape) are left out. */
export function decodeHistory(text: string): KeptEntry[] {
  let raw: unknown;
  try {
    raw = JSON.parse(text);
  } catch {
    return [];
  }
  if (!Array.isArray(raw)) return [];
  return raw.flatMap((e) => (isObj(e) && validGenerated(e.g) ? [{ g: e.g, locked: e.locked === true }] : []));
}
