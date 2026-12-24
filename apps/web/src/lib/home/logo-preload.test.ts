import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';
import { ART, still } from '$lib/art/style.svelte';
import { BP, below } from '$lib/breakpoints';

const html = readFileSync(new URL('../../app.html', import.meta.url), 'utf8');
const hero = readFileSync(new URL('./LogoHero.svelte', import.meta.url), 'utf8');

describe('the front page logo pictures', () => {
  it('only the dark theme asks for the dark picture early, and the markup keeps both lazy', () => {
    // The hint in app.html (not for light) and the markup describe the same picture.
    expect(html).toContain(`imagesizes', '${below(BP.panel)} 340px, 660px'`);
    expect(html).toContain("dataset.theme !== 'light'");
    for (const m of hero.match(/<img [^>]*logo-3d-[^>]*>/g) ?? []) expect(m).toContain('loading="lazy"');
    expect(hero.match(/<img [^>]*logo-3d-[^>]*>/g)).toHaveLength(2);
    for (const [file, w] of [['logo-3d-dark-420.avif', 420], ['logo-3d-dark.avif', 840]] as const) {
      // Asked for early in the style the site shows by default.
      expect(html).toContain(`${still(file, ART)} ${w}w`);
      expect(hero).toContain(`\${still('${file}')} ${w}w`);
    }
  });
});
