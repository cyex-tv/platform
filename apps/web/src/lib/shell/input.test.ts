import { describe, expect, it } from 'vitest';
import { firstInput, INPUT_KEY, inputOf } from './input';

describe('inputOf', () => {
  it('counts only a finger as touch: a mouse and a pen get the compact menus', () => {
    expect(inputOf('touch')).toBe('touch');
    expect(inputOf('mouse')).toBe('mouse');
    expect(inputOf('pen')).toBe('mouse');
    expect(inputOf('')).toBe('mouse');
  });
});

describe('the first guess', () => {
  it('is the pointer last used on this device, else the device answer', () => {
    // A touchscreen laptop used with a mouse: the device says finger, the last pointer was a mouse.
    expect(firstInput('mouse', true)).toBe('mouse');
    expect(firstInput('touch', false)).toBe('touch');
    expect(firstInput(null, true)).toBe('touch');
    expect(firstInput(null, false)).toBe('mouse');
    expect(firstInput('junk', true)).toBe('touch');
  });

  it('is made in app.html before the first paint, the same way watchInput starts', async () => {
    const { readFileSync } = await import('node:fs');
    const html = readFileSync(new URL('../../app.html', import.meta.url), 'utf8');
    const own = readFileSync(new URL('./input.ts', import.meta.url), 'utf8');
    const query = "'(hover: none) and (pointer: coarse)'";
    // Regression (2026/12/22): app.html used only the device answer, so on a device reporting a finger
    // every control painted at 44px and dropped to 36px when the mouse moved after load.
    expect(html).toContain(`var coarse = window.matchMedia(${query}).matches;`);
    expect(html).toContain(`localStorage.getItem('${INPUT_KEY}')`);
    expect(html).toContain(
      "dataset.input = lastInput === 'touch' || lastInput === 'mouse' ? lastInput : coarse ? 'touch' : 'mouse'",
    );
    expect(own).toContain(`matchMedia(${query})`);
  });
});
