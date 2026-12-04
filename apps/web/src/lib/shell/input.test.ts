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
