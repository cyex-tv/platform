// @vitest-environment node
import { describe, expect, it } from 'vitest';
import { bandPoints, bowLoop, ribbonPoints } from './gift-shape';

describe('the gift box’s shapes', () => {
  it('the bow is two straight-edged loops that mirror each other', () => {
    expect(bowLoop(1)).toHaveLength(4);
    expect(bowLoop(-1)).toEqual(bowLoop(1).map(([x, y, z]) => [-x, y, z]));
  });

  it('the ribbon runs up one side, under the box and up the other, open at the top', () => {
    expect(ribbonPoints(1, 2, 'x')).toEqual([[-1, 2, 0], [-1, 0, 0], [1, 0, 0], [1, 2, 0]]);
    expect(ribbonPoints(1, 2, 'z')).toEqual([[0, 2, -1], [0, 0, -1], [0, 0, 1], [0, 2, 1]]);
    expect(bandPoints(1, -0.2, 0.2, 'x')).toHaveLength(4);
  });
});
