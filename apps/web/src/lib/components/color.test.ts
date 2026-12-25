import { describe, expect, it } from 'vitest';
import { follow, hexToHsv, hsvToHex } from './color';

describe('colour maths', () => {
  it('goes there and back for any colour', () => {
    for (const hex of ['#000000', '#ffffff', '#ff0000', '#00ff00', '#0000ff', '#145aff', '#ff6fb5', '#7f7f7f', '#010203', '#fefdfc']) expect(hsvToHex(hexToHsv(hex))).toBe(hex);
  });
  it('wraps the hue at both ends', () => {
    expect(hsvToHex({ h: 0, s: 1, v: 1 })).toBe('#ff0000');
    expect(hsvToHex({ h: 360, s: 1, v: 1 })).toBe('#ff0000');
  });
  it('keeps the hue on a grey and the saturation on black', () => {
    const was = { h: 210, s: 0.8, v: 0.9 };
    expect(follow('#808080', was).h).toBe(210);
    expect(follow('#000000', was)).toEqual({ h: 210, s: 0.8, v: 0 });
  });
  it('leaves the handles alone for the colour they already show', () => {
    const was = { h: 210.3, s: 0.801, v: 0.9 };
    expect(follow(hsvToHex(was), was)).toBe(was);
  });
});
