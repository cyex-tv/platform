// What the drawing code asks of a canvas (jsdom has none): the settings each drawing is painted
// with, and when it goes through a layer. The pixels themselves are checked in a browser.
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { drawShape, layerRect } from './render';
import type { Shape } from './model';

type Call = [string, ...unknown[]];
function fake(width: number, height: number) {
  const calls: Call[] = [];
  const props: Record<string, unknown> = {};
  const ctx = new Proxy({} as Record<string, unknown>, {
    get: (_, k: string) => (k === 'canvas' ? { width, height } : k === 'calls' ? calls : k in props ? props[k] : (...a: unknown[]) => void calls.push([k, ...a, ...(k === 'stroke' ? [props.strokeStyle, props.lineWidth, props.globalAlpha] : k === 'fill' ? [props.fillStyle] : [])])),
    set: (_, k: string, v) => ((props[k] = v), true),
  });
  return { ctx: ctx as unknown as CanvasRenderingContext2D, calls, props };
}
const made: ReturnType<typeof fake>[] = [];
beforeEach(() => {
  made.length = 0;
  vi.stubGlobal('OffscreenCanvas', class {
    f: ReturnType<typeof fake>;
    constructor(public width: number, public height: number) {
      made.push((this.f = fake(width, height)));
    }
    getContext() {
      return this.f.ctx;
    }
  });
});

const rect = (p: Partial<Shape> = {}): Shape => ({ id: 1, kind: 'rect', pts: [20, 20, 40, 20], color: '#111111', fill: '#222222', width: 4, filled: false, outlined: true, frames: null, ...p });
const names = (c: Call[]) => c.map((x) => x[0]);

describe('drawShape', () => {
  it('paints a sharp drawing straight on, with its opacity', () => {
    const f = fake(100, 100);
    drawShape(f.ctx, rect({ opacity: 0.5 }), [1, 0, 0, 1, 0, 0]);
    expect(made).toHaveLength(0);
    expect(f.calls.find((c) => c[0] === 'stroke')).toEqual(['stroke', '#111111', 4, 0.5]);
  });

  it('rounds corners no further than half the short side', () => {
    const f = fake(100, 100);
    drawShape(f.ctx, rect({ radius: 99 }), [1, 0, 0, 1, 0, 0]);
    expect(f.calls.find((c) => c[0] === 'roundRect')).toEqual(['roundRect', 20, 20, 40, 20, 10]);
  });

  it('paints a see-through fill and outline as one layer', () => {
    const f = fake(100, 100);
    drawShape(f.ctx, rect({ filled: true, opacity: 0.5 }), [1, 0, 0, 1, 0, 0]);
    expect(names(f.calls)).toContain('drawImage');
    expect(names(f.calls)).not.toContain('fill');
    expect(names(made[0].calls)).toEqual(expect.arrayContaining(['fill', 'stroke']));
  });

  it('blurs soft edges in canvas pixels, and keeps the layer for the next frame', () => {
    const f = fake(400, 200);
    const s = rect({ soft: 6 });
    // Output stretched to twice the width: the layer keeps the picture's proportions.
    drawShape(f.ctx, s, [2, 0, 0, 1, 0, 0]);
    expect(made).toHaveLength(1);
    expect(made[0].props.shadowBlur as number).toBeCloseTo(12, 0);
    drawShape(f.ctx, s, [2, 0, 0, 1, 0, 0]);
    expect(made).toHaveLength(1);
    drawShape(f.ctx, { ...s }, [2, 0, 0, 1, 0, 0]);
    expect(made).toHaveLength(2);
  });

  it('never asks for a blur so small that the browser drops the drawing', () => {
    const f = fake(56, 40);
    drawShape(f.ctx, rect({ soft: 2 }), [0.2, 0, 0, 0.2, 0, 0]);
    expect(made[0].props.shadowBlur as number).toBeGreaterThan(1.8);
    // The layer is shrunk back to the same place.
    expect(f.calls.find((c) => c[0] === 'drawImage')?.slice(2)).toEqual([2, 2, 12, 8]);
  });

  it('cuts the layer to the picture and skips a drawing off it', () => {
    expect(layerRect(rect(), [1, 0, 0, 1, 0, 0], 50, 200)).toEqual({ x: 17, y: 17, w: 33, h: 26 });
    expect(layerRect(rect(), [1, 0, 0, 1, -200, 0], 50, 200)).toBeNull();
  });
});
