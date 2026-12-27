// @vitest-environment node
import { Mesh, type BufferGeometry, Group } from 'three';
import { describe, expect, it } from 'vitest';
import { CARRIAGE, RAILS, SHOWCASE } from '$lib/subscription/showcase';
import { DECK_PANES } from './showcase-geometry';

// The cyex deck picture is an exact 2 x 2 grid: four equal panes, equal gaps, one of them lit.
describe('the deck showcase picture', () => {
  it('has four panes of one size in a 2 x 2 grid with equal gaps', () => {
    expect(DECK_PANES).toHaveLength(4);
    const [a, b, c, d] = DECK_PANES;
    for (const p of DECK_PANES) expect([p.w, p.h]).toEqual([a.w, a.h]);
    expect([a.y, c.y]).toEqual([b.y, d.y]);
    expect([a.x, b.x]).toEqual([c.x, d.x]);
    const gapX = b.x - (a.x + a.w);
    const gapY = c.y - (a.y + a.h);
    expect(gapX).toBe(gapY);
    expect(gapX).toBeGreaterThan(0);
    expect(DECK_PANES.filter((p) => p.lit)).toHaveLength(1);
  });
});

describe('the API picture', () => {
  it('has its lit frame clear of both rails and of both ends, all the way', () => {
    const [over, under] = RAILS;
    expect(over + 1).toBeLessThan(CARRIAGE.y);
    expect(under - 1).toBeGreaterThan(CARRIAGE.y + CARRIAGE.h);
    const by = CARRIAGE.by / 0.036; // scene units to grid units
    expect(CARRIAGE.x - by).toBeGreaterThan(39);
    expect(CARRIAGE.x + CARRIAGE.w + by).toBeLessThan(81);
  });
});

describe('every showcase picture', () => {
  it.each(Object.entries(SHOWCASE))('%s is metal with a lit part, whole shapes throughout', (_kind, build) => {
    const root = new Group();
    const made = { ink: 0, neon: 0 };
    const part = (what: keyof typeof made) => (g: BufferGeometry) => {
      made[what]++;
      const at = g.getAttribute('position').array;
      expect(Array.from(at).every(Number.isFinite)).toBe(true);
      return new Mesh(g);
    };
    build({ root, ink: part('ink'), matte: part('ink'), neon: part('neon'), glass: part('neon') });
    expect(made.ink).toBeGreaterThan(0);
    expect(made.neon).toBeGreaterThan(0);
    expect(root.children.length).toBeGreaterThan(2);
  });
});
