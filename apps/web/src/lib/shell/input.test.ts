import { describe, expect, it } from 'vitest';
import { inputOf } from './input';

describe('inputOf', () => {
  it('counts only a finger as touch: a mouse and a pen get the compact menus', () => {
    expect(inputOf('touch')).toBe('touch');
    expect(inputOf('mouse')).toBe('mouse');
    expect(inputOf('pen')).toBe('mouse');
    expect(inputOf('')).toBe('mouse');
  });
});

describe('the first guess', () => {
  it('is made in app.html before the first paint, with the same query watchInput starts from', async () => {
    const { readFileSync } = await import('node:fs');
    const html = readFileSync(new URL('../../app.html', import.meta.url), 'utf8');
    const own = readFileSync(new URL('./input.ts', import.meta.url), 'utf8');
    const query = "'(hover: none) and (pointer: coarse)'";
    expect(html).toContain(`dataset.input = window.matchMedia(${query}).matches ? 'touch' : 'mouse'`);
    expect(own).toContain(`matchMedia(${query})`);
  });
});
