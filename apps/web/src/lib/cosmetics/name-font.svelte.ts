// Name fonts (ADR 0094): the font a subscriber's username is drawn in. The files are on our CDN,
// small and already sized to match ordinary text; each is fetched the first time a name on the page
// needs it, and until it is there the name shows in the normal font. They hold A-Z a-z 0-9 _ only,
// so a name with anything else keeps the normal font as a whole.
import { loadCatalog } from './store.svelte';

const LETTERS = /^[A-Za-z0-9_]+$/;

/** Whether the fonts have every character of this name. */
export const fontFits = (name: string): boolean => LETTERS.test(name);

const family = (id: string) => `cyex-name-${id}`;
const ready = $state<Record<string, true>>({});
const asked = new Set<string>();

async function load(id: string) {
  const font = (await loadCatalog()).fonts.find((f) => f.id === id);
  if (!font) return;
  document.fonts.add(await new FontFace(family(id), `url(${JSON.stringify(font.url)})`).load());
  ready[id] = true;
}

/** Fetches a font once; a failed one is tried again by the next name that wants it. */
export function wantFont(id: string) {
  if (asked.has(id) || typeof FontFace === 'undefined') return;
  asked.add(id);
  load(id).catch(() => asked.delete(id));
}

/** The font family for a name once its font is here, else null. Reactive. */
export const fontOf = (id: string | null | undefined, name: string): string | null =>
  id && ready[id] && fontFits(name) ? family(id) : null;

type Ink = { up: number; down: number };
/** How far a text's letters reach from the baseline, as shares of the font size. */
function inkOf(family: string, text: string): Ink | null {
  const ctx = document.createElement('canvas').getContext('2d');
  if (!ctx) return null;
  ctx.font = `400 200px ${family}`;
  const m = ctx.measureText(text);
  return { up: m.actualBoundingBoxAscent / 200, down: m.actualBoundingBoxDescent / 200 };
}

/**
 * The size (px) that makes a name look as tall as in any other font, for a list of fonts side by
 * side: midway between equally tall small letters (alone, long tails and loops look too big) and
 * an equally tall whole name (alone, they shrink its letters). `shift` moves its letters to the
 * middle of the line. Longer names are drawn smaller, the same in every font.
 */
export function evenFit(whole: Ink, small: Ink, length: number): { size: number; shift: number } {
  const tall = Math.max(16, 24 * Math.min(1, 10 / length));
  const size = Math.sqrt((tall / (whole.up + whole.down)) * ((tall * 0.62) / (small.up + small.down)));
  // Every file has the same ascent and descent (0.97 and 0.25), so its baseline is this far below the middle.
  return { size, shift: ((whole.up - whole.down) / 2 - 0.36) * size };
}

/** `evenFit` for a name in a font, once the font is here. Only for lists of fonts: elsewhere a name keeps its size. */
export function evenFontFit(id: string, name: string): { size: number; shift: number } | null {
  const family = fontOf(id, name);
  const whole = family && inkOf(family, name);
  const small = family && inkOf(family, 'x');
  return whole && small && whole.up + whole.down > 0 && small.up + small.down > 0 ? evenFit(whole, small, name.length) : null;
}
