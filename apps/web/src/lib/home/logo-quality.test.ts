import { describe, expect, it } from 'vitest';
import { frameBudget, startQuality } from './logo-quality';

describe('3D logo quality', () => {
  it('starts low-power devices, and anyone who asks, on the light step', () => {
    expect(startQuality({ memory: 8, cores: 8 })).toBe('high');
    expect(startQuality({ memory: undefined, cores: undefined })).toBe('high');
    expect(startQuality({ memory: 4, cores: 8 })).toBe('low');
    expect(startQuality({ memory: 8, cores: 4 })).toBe('low');
    expect(startQuality({ memory: 16, cores: 16, forceLow: true })).toBe('low');
  });

  it('steps down once frames run long, after the warm-up, and only once', () => {
    const b = frameBudget({ limit: 24, window: 10, warmup: 5 });
    for (let i = 0; i < 5; i++) expect(b.add(100)).toBe(false); // warm-up ignored
    for (let i = 0; i < 30; i++) expect(b.add(16.7)).toBe(false);
    let tripped = 0;
    for (let i = 0; i < 30; i++) tripped += b.add(40) ? 1 : 0;
    expect(tripped).toBe(1);
  });

  it('holds steady at 60 fps with the odd long frame', () => {
    const b = frameBudget({ limit: 24, window: 60, warmup: 0 });
    let tripped = false;
    for (let i = 0; i < 600; i++) tripped ||= b.add(i % 30 === 0 ? 50 : 16.7);
    expect(tripped).toBe(false);
  });
});
