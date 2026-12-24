// Which look the site's 3D objects have. The site ships one (ART); while the owner compares them,
// `?art=chrome|dots|acrylic|crystal` on any address switches for this tab and shows a small picker (ArtPicker).
import { untrack } from 'svelte';

export type ArtStyle = 'chrome' | 'dots' | 'acrylic' | 'crystal';
export const ART_STYLES: { id: ArtStyle; label: string }[] = [
  { id: 'chrome', label: 'Chrome' },
  { id: 'dots', label: 'Points of light' },
  { id: 'acrylic', label: 'Lit acrylic' },
  { id: 'crystal', label: 'Clear prism' },
];
export const ART: ArtStyle = 'crystal';
const KEY = 'cyex.art';

const known = (v: string | null): ArtStyle | null => ART_STYLES.find((s) => s.id === v)?.id ?? null;

export class ArtChoice {
  current = $state<ArtStyle>(ART);
  /** Someone is comparing: the picker shows. */
  comparing = $state(false);

  /** After the page took over (the server always sends ART's pictures). */
  start() {
    let picked = known(new URLSearchParams(location.search).get('art'));
    try {
      picked ??= known(sessionStorage.getItem(KEY));
    } catch {
      /* no storage: the address alone decides */
    }
    if (picked) this.pick(picked);
  }

  pick(style: ArtStyle) {
    this.current = style;
    this.comparing = true;
    try {
      sessionStorage.setItem(KEY, style);
    } catch {
      /* lasts as long as the page */
    }
  }
}
export const art = new ArtChoice();

/** Where a style's still pictures are: `/home/…` for chrome, a folder beside it for the others. */
export const still = (file: string, style: ArtStyle = art.current): string => `/home/${style === 'chrome' ? '' : `${style}/`}${file}`;

/** onMount for a live object: set up once, and again (after its clean-up) when the look changes. */
export function onStyle(setup: () => (() => void) | void) {
  $effect(() => {
    void art.current;
    return untrack(setup);
  });
}
