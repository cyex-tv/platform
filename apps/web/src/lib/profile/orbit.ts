import type { Mesh } from 'three';
import { contact, Outline } from './outline';

export const TURN_SECONDS = 60;
export const HALF_HEIGHT = 16;

// Keep the drawing inset from the simulation walls. The 3D bars can bounce
// against a wall without their neon bloom reaching the canvas edge.
export function bounds(width: number, height: number) {
  const pad = Math.min(10, height * 0.09);
  const scale = Math.max(0, Math.min((height - 2 * pad) / 32, (width - 2 * pad) / 32));
  return { scale, halfWidth: scale ? (width - 2 * pad) / (2 * scale) : 0 };
}

type Body = {
  shape: Outline; vx: number; vy: number;
  angle: number; spin: number; size: number;
};

export function seed(halfWidth: number, create: (lit: boolean) => Mesh): Body[] {
  const pieces: Body[] = [];
  if (halfWidth < 22) return pieces;
  for (const side of [-1, 1]) {
    for (let i = 0; i < 3; i++) {
      const size = [0.33, 0.43, 0.26][i] * Math.min(1, (halfWidth - 16) / 14);
      const mesh = create(i === 1);
      mesh.scale.setScalar(size);
      const sign = side * (i % 2 ? 1 : -1);
      // Stagger the rows so the six pieces also fit in a narrow banner.
      mesh.position.set(side * (16 + (i + 0.5) * (halfWidth - 16) / 3), side * (i - 1) * 9, 0);
      pieces.push({
        size, shape: new Outline(mesh),
        vx: sign * (0.94 + i * 0.13), vy: sign * (0.52 + i * 0.06),
        angle: side * (0.47 + i * 0.86), spin: 0.08 * sign,
      });
    }
  }
  return pieces;
}

// The mark stays on its axle. Two free pieces share the impulse by area.
function collide(a: Body, other: Outline, b?: Body) {
  const hit = contact(a.shape, other);
  if (!hit) return;
  const { nx, ny, depth } = hit;
  const share = b ? b.size ** 2 / (a.size ** 2 + b.size ** 2) : 1;
  const speed = (a.vx - (b?.vx ?? 0)) * nx + (a.vy - (b?.vy ?? 0)) * ny;
  const impulse = -(b ? 1.83 : 1.9) * Math.min(0, speed);
  function push(o: Body, k: number) {
    o.shape.x += nx * depth * k;
    o.shape.y += ny * depth * k;
    o.vx += nx * impulse * k;
    o.vy += ny * impulse * k;
    if (impulse) o.spin = -o.spin;
  }
  push(a, share);
  if (b) push(b, share - 1);
}

export const tilt = 0.21;

export function advance(pieces: Body[], half: number, mark: Outline[], elapsed: number, dt: number) {
  if (!pieces.length) return;
  for (const bar of mark) bar.project();
  pieces.forEach((o, i) => {
    const scale = Math.max(1, Math.hypot(o.vx, o.vy) / 1.8);
    o.vx /= scale;
    o.vy /= scale;
    o.angle += o.spin * dt;
    o.shape.mesh.rotation.set(0.3 + i * 0.13 + elapsed * 0.055, i * 0.7 + elapsed * 0.06, o.angle);
    o.shape.project();
    o.shape.x += o.vx * dt;
    o.shape.y += o.vy * dt;
  });
  for (let pass = 0; pass < 3; pass++) {
    pieces.forEach((o, i) => {
      for (let j = 0; j < i; j++) collide(o, pieces[j].shape, pieces[j]);
      for (const bar of mark) collide(o, bar);
      const shape = o.shape;
      for (const axis of ['x', 'y'] as const) {
        const limit = axis === 'x' ? half - shape.halfWidth : HALF_HEIGHT - shape.halfHeight;
        if (Math.abs(shape[axis]) <= limit) continue;
        const v = axis === 'x' ? 'vx' : 'vy';
        const sign = Math.sign(shape[axis]);
        shape[axis] = sign * limit;
        o[v] = -sign * Math.abs(o[v]);
      }
    });
  }
  for (const { shape } of pieces) shape.mesh.position.set(shape.x, shape.y, 0);
}
