// The colour a name is drawn in when it has no paint (platform rule): the account's role colour
// (`nameColor`, the API's choice of the highest coloured role), or the plain text colour when it
// has none. A role colour can be too pale for the light theme or too dark for the dark one, so
// each theme gets its own ink: the colour itself where it reaches 3:1 on that ground, else the
// colour mixed toward the text colour until it does (in CSS, so it follows the theme).
import { contrast, FLOOR_RATIO, GROUND, safeColor } from './paint';

export type NameInk = { dark: string; light: string };

/** Steps of mixing toward the ground's text colour, tried in order. */
const MIX = [0, 20, 35, 50, 65, 80];
const TEXT = { dark: '#eceef3', light: '#0d0f14' } as const;

function mixHex(a: string, b: string, pct: number): string {
  const ch = (h: string, i: number) => parseInt(h.slice(i, i + 2), 16);
  const out = [1, 3, 5].map((i) => Math.round(ch(a, i) * (1 - pct / 100) + ch(b, i) * (pct / 100)));
  return `#${out.map((v) => v.toString(16).padStart(2, '0')).join('')}`;
}

function inkOn(c: string, ground: 'dark' | 'light'): string {
  for (const pct of MIX) {
    const ink = pct ? mixHex(c, TEXT[ground], pct) : c;
    if (contrast(ink, GROUND[ground]) >= FLOOR_RATIO) return ink;
  }
  return `var(--text)`;
}

/** The ink for a role colour in each theme, or null for a plain name (drawn in the text colour). */
export function nameInk(color: string | null | undefined): NameInk | null {
  const c = safeColor(color)?.slice(0, 7);
  if (!c) return null;
  return { dark: inkOn(c, 'dark'), light: inkOn(c, 'light') };
}
