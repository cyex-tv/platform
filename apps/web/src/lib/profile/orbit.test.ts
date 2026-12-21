import { describe, expect, it } from 'vitest';
import { Group, Mesh } from 'three';
import { BARS, CENTER } from '../home/logo';
import { DEPTH, frame } from '../home/logo-frame';
import { contact, Outline } from './outline';
import { advance, bounds, HALF_HEIGHT, seed, tilt, TURN_SECONDS } from './orbit';

const white = frame(BARS[0]), blue = frame(BARS[1]);
const create = (lit: boolean) => new Mesh(lit ? blue : white);

describe('profile banner motion', () => {
  it('leaves room for the glow and keeps two blue and four white pieces', () => {
    for (const [w, h] of [[420, 40], [800, 120], [395, 112], [120, 86]]) {
      const { scale, halfWidth } = bounds(w, h);
      expect(HALF_HEIGHT * scale).toBeLessThan(h * 0.42);
      expect(halfWidth * scale).toBeLessThan(w / 2);
      const pieces = seed(halfWidth, create);
      expect(pieces).toHaveLength(6);
      expect(pieces.filter(o => o.shape.mesh.geometry === blue)).toHaveLength(2);
    }
    expect(seed(bounds(80, 80).halfWidth, create)).toHaveLength(0);
  });

  it('allows edge-on frames to approach until the visible edges meet', () => {
    const a = new Outline(create(false)), b = new Outline(create(true));
    for (const shape of [a, b]) {
      shape.mesh.rotation.y = Math.PI / 2;
      shape.mesh.scale.setScalar(0.3);
      shape.project();
    }
    a.x = DEPTH * 0.3 + 0.01;
    expect(contact(a, b)).toBeUndefined();
    a.x -= 0.02;
    expect(contact(a, b)?.depth).toBeCloseTo(0.01, 5);
  });

  it('rejects false contact between parallel slanted bars with overlapping bounding boxes', () => {
    const a = new Outline(create(false)), b = new Outline(create(false));
    for (const shape of [a, b]) {
      shape.mesh.rotation.z = Math.PI / 4;
      shape.project();
    }
    a.x = -4.3;
    a.y = 4.3;
    expect(contact(a, b)).toBeUndefined();
    a.x = -4.1;
    a.y = 4.1;
    expect(contact(a, b)?.depth).toBeGreaterThan(0);
  });

  it('keeps closing the gap between moving frames until their outlines touch', () => {
    const [a, b] = seed(60, create);
    a.angle = b.angle = 0;
    a.vx = 1;
    b.vx = -1;
    a.shape.mesh.position.set(28, 0, 0);
    b.shape.mesh.position.set(34, 0, 0);
    // The former discs overlap here, but the rotated meshes are still apart.
    advance([a, b], 60, [], 0, 0);
    expect(a.vx).toBe(1);
    expect(b.vx).toBe(-1);
    b.shape.mesh.position.x = 33.5;
    advance([a, b], 60, [], 0, 0);
    expect(a.vx).toBeLessThan(0);
    expect(b.vx).toBeGreaterThan(0);
  });

  it('deflects a moving piece off a turning logo only on contact', () => {
    const [piece] = seed(60, create);
    const mark = new Outline(create(true));
    mark.mesh.rotation.y = Math.PI / 2;
    piece.angle = 0;
    piece.vx = -1;
    piece.shape.mesh.position.set(5, 0, 0);
    advance([piece], 60, [mark], 0, 0);
    expect(piece.vx).toBe(-1);
    piece.shape.mesh.position.x = 4.4;
    advance([piece], 60, [mark], 0, 0);
    expect(piece.vx).toBeGreaterThan(0);
  });

  it('keeps the silhouettes inside the padded area through a full revolution', () => {
    const half = bounds(395, 112).halfWidth;
    const pieces = seed(half, create);
    const model = new Group(), axle = new Group();
    model.add(axle);
    model.rotation.z = tilt;
    const mark = BARS.map(b => {
      const m = create(b.lit);
      m.position.set(b.x + b.w / 2 - CENTER.x, CENTER.y - b.y - b.h / 2, 0);
      axle.add(m);
      return new Outline(m);
    });
    let clearance = Infinity;
    for (let i = 0; i < TURN_SECONDS * 30; i++) {
      axle.rotation.y = 0.36 + 2 * Math.PI * i / (TURN_SECONDS * 30);
      advance(pieces, half, mark, i / 30, 1 / 30);
      for (const { shape: o } of pieces) {
        clearance = Math.min(clearance, half - Math.abs(o.x) - o.halfWidth, HALF_HEIGHT - Math.abs(o.y) - o.halfHeight);
      }
    }
    expect(clearance).toBeGreaterThan(-1e-8);
  });
});
