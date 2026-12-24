import { existsSync, readdirSync } from 'node:fs';
import { beforeEach, describe, expect, it } from 'vitest';
import { ART, ART_STYLES, ArtChoice, still } from './style.svelte';

const home = 'static/home/';

describe('the style of the 3D art', () => {
  beforeEach(() => {
    sessionStorage.clear();
    history.replaceState(null, '', '/');
  });

  it('is the site’s own unless a link asks to compare, and stays picked on the next page', () => {
    const first = new ArtChoice();
    first.start();
    expect([first.current, first.comparing]).toEqual([ART, false]);
    history.replaceState(null, '', '/?art=acrylic');
    const second = new ArtChoice();
    second.start();
    expect([second.current, second.comparing]).toEqual(['acrylic', true]);
    second.pick('dots');
    history.replaceState(null, '', '/shop');
    const third = new ArtChoice();
    third.start();
    expect([third.current, third.comparing]).toEqual(['dots', true]);
  });

  it('takes no style it doesn’t know', () => {
    history.replaceState(null, '', '/?art=../x');
    const a = new ArtChoice();
    a.start();
    expect(a.current).toBe(ART);
  });

  it('has every still picture in every style', () => {
    const files = readdirSync(home).filter((f) => /^(art|logo-3d)-.*-(dark|light)(-420)?\.(webp|avif)$/.test(f));
    expect(files.length).toBeGreaterThan(30);
    for (const { id } of ART_STYLES) for (const f of files) expect(existsSync(`static${still(f, id)}`), `${id} ${f}`).toBe(true);
  });
});
