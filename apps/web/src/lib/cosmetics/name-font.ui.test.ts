// Name fonts (ADR 0094): fetched once, only when a name on the page needs one, and never for a name
// the files don't have every character of.
import { render } from '@testing-library/svelte';
import { tick } from 'svelte';
import { beforeEach, describe, expect, it, vi } from 'vitest';

const made: string[] = [];
let fails = false;
vi.stubGlobal('FontFace', class {
  constructor(public family: string, public src: string) { made.push(family); }
  load = async () => { if (fails) throw new Error('offline'); return this; };
});
Object.defineProperty(document, 'fonts', { value: { add: vi.fn() }, configurable: true });
vi.mock('$lib/api', () => ({
  gql: async () => ({}),
  gqlPublic: async () => ({ cosmetics: { badges: [], paints: [], fonts: ['retro', 'slab', 'pixel'].map((id) => ({ id, name: id, url: `https://cdn.test/${id}.woff2` })) } }),
}));
const { default: PaintedName } = await import('./PaintedName.svelte');

const settle = async () => { for (let i = 0; i < 5; i++) { await new Promise((r) => setTimeout(r)); await tick(); } };
const name = (c: HTMLElement) => c.querySelector<HTMLElement>('.txt')!;

describe('a name in a font', () => {
  beforeEach(() => { made.length = 0; fails = false; });

  it('is normal until the font is here, and asks for it once', async () => {
    const a = render(PaintedName, { name: 'lumen_fox', font: 'retro' });
    const b = render(PaintedName, { name: 'quietoak', font: 'retro' });
    expect(name(a.container).classList.contains('fonted')).toBe(false);
    await settle();
    expect(made).toEqual(['cyex-name-retro']);
    for (const c of [a, b]) {
      expect(name(c.container).classList.contains('fonted')).toBe(true);
      expect(name(c.container).style.getPropertyValue('--nf')).toBe('cyex-name-retro');
    }
  });

  it('stays normal as a whole when a character is missing, with nothing fetched', async () => {
    const { container } = render(PaintedName, { name: 'lumenキツネ', font: 'slab' });
    await settle();
    expect(made).toEqual([]);
    expect(name(container).classList.contains('fonted')).toBe(false);
  });

  it('asks the box that cuts long names for room, and gives it back', async () => {
    const box = document.body.appendChild(document.createElement('div'));
    box.style.textOverflow = 'ellipsis';
    const { rerender, unmount } = render(PaintedName, { target: box, props: { name: 'lumen_fox', font: 'retro' } });
    await settle();
    expect(box.dataset.nameRoom).toBe('');
    await rerender({ name: 'lumen_fox', font: null });
    expect(box.dataset.nameRoom).toBeUndefined();
    unmount();
    box.remove();
  });

  it('tries again after a failed download, and ignores a font that is gone', async () => {
    fails = true;
    const first = render(PaintedName, { name: 'nora_byte', font: 'pixel' });
    render(PaintedName, { name: 'nora_byte', font: 'gone' });
    await settle();
    expect(name(first.container).classList.contains('fonted')).toBe(false);
    fails = false;
    const second = render(PaintedName, { name: 'pixelmoth', font: 'pixel' });
    await settle();
    expect(name(second.container).classList.contains('fonted')).toBe(true);
    expect(made).toEqual(['cyex-name-pixel', 'cyex-name-pixel']);
  });
});
