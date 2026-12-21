import { BARS, CENTER } from '../home/logo';

export const TURN_SECONDS = 96;
export const HALF_HEIGHT = 16;

// Keep the drawing inset from the simulation walls. The 3D bars can bounce
// against a wall without their neon bloom reaching the canvas edge.
export function bounds(width: number, height: number) {
  const pad = Math.min(10, height * 0.09);
  const scale = Math.max(0, Math.min((height - 2 * pad) / 32, (width - 2 * pad) / 32));
  return { scale, halfWidth: scale ? (width - 2 * pad) / (2 * scale) : 0 };
}

export type Body = {
  x: number; y: number; vx: number; vy: number;
  angle: number; spin: number; radius: number; size: number; lit: boolean;
};

export function seed(halfWidth: number): Body[] {
  const pieces: Body[] = [];
  const n = Math.min(7, Math.max(0, Math.floor((halfWidth - 16) / 11)));
  for (const side of [-1, 1]) {
    for (let i = 0; i < n; i++) {
      const size = [0.33, 0.43, 0.26, 0.37, 0.23, 0.31, 0.35][i];
      const lit = i === 1 || i === 5;
      const sign = side * (i % 2 ? 1 : -1);
      pieces.push({
        size, lit, radius: size * (lit ? 9.8 : 8.35),
        x: side * (16 + (i + 0.5) * (halfWidth - 16) / n),
        y: -sign * (i % 3 + 1) * 2.5,
        vx: sign * (0.94 + i * 0.13), vy: sign * (0.52 + i * 0.06),
        angle: side * (0.47 + i * 0.86), spin: 0.08 * sign,
      });
    }
  }
  return pieces;
}

// Each little frame travels inside a disc. Resolve only closing velocities,
// sharing the impulse in proportion to inverse mass (area in screen space).
function collide(a: Body, b: Body) {
  const dx = a.x - b.x, dy = a.y - b.y, reach = a.radius + b.radius;
  if (dx * dx + dy * dy >= reach * reach) return;
  const d = Math.hypot(dx, dy);
  const nx = d ? dx / d : 1, ny = d ? dy / d : 0;
  const share = b.size ** 2 / (a.size ** 2 + b.size ** 2);
  const impulse = -1.83 * Math.min(0, (a.vx - b.vx) * nx + (a.vy - b.vy) * ny);
  function push(o: Body, k: number) {
    o.x += nx * (reach - d) * k;
    o.y += ny * (reach - d) * k;
    o.vx += nx * impulse * k;
    o.vy += ny * impulse * k;
    if (impulse) o.spin = -o.spin;
  }
  push(a, share);
  push(b, share - 1);
}

export const tilt = 0.21;
const c = Math.cos(tilt), s = Math.sin(tilt);

// In the logo's tilted coordinate system the three bars project to rectangles.
// The depth of a bar contributes to its width as the mark turns edge-on.
function deflect(o: Body, angle: number) {
  const cos = Math.cos(angle), depth = 2.1 * Math.abs(Math.sin(angle));
  for (const bar of BARS) {
    const x = c * o.x + s * o.y, y = c * o.y - s * o.x;
    const cx = (bar.x + bar.w / 2 - CENTER.x) * cos, cy = CENTER.y - bar.y - bar.h / 2;
    const w = Math.abs(cos) * bar.w / 2 + depth;
    const dx = x - cx, dy = y - cy;
    const px = w + o.radius - Math.abs(dx), py = bar.h / 2 + o.radius - Math.abs(dy);
    if (px <= 0 || py <= 0) continue;
    const nx = px < py ? Math.sign(dx) || 1 : 0;
    const ny = px < py ? 0 : Math.sign(dy) || 1;
    const ux = nx * c - ny * s, uy = nx * s + ny * c;
    o.x += ux * Math.min(px, py);
    o.y += uy * Math.min(px, py);
    const speed = Math.min(0, o.vx * ux + o.vy * uy);
    o.vx -= 1.9 * speed * ux;
    o.vy -= 1.9 * speed * uy;
    if (speed < 0) o.spin = -o.spin;
  }
}

export function advance(pieces: Body[], half: number, angle: number, dt: number) {
  for (const o of pieces) {
    const scale = Math.max(1, Math.hypot(o.vx, o.vy) / 1.8);
    o.vx /= scale;
    o.vy /= scale;
    o.x += o.vx * dt;
    o.y += o.vy * dt;
    o.angle += o.spin * dt;
  }
  for (let pass = 0; pass < 3; pass++) {
    pieces.forEach((o, i) => {
      for (let j = 0; j < i; j++) collide(o, pieces[j]);
      if (Math.abs(o.x) < 21) deflect(o, angle);
      for (const axis of ['x', 'y'] as const) {
        const limit = (axis === 'x' ? half : HALF_HEIGHT) - o.radius;
        if (Math.abs(o[axis]) <= limit) continue;
        const v = axis === 'x' ? 'vx' : 'vy';
        const sign = Math.sign(o[axis]);
        o[axis] = sign * limit;
        o[v] = -sign * Math.abs(o[v]);
      }
    });
  }
}
