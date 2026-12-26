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
