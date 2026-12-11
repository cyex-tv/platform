import { render } from '@testing-library/svelte';
import { describe, expect, it } from 'vitest';
import ModifiedText from './ModifiedText.svelte';

const pic = (w = 28) => ({ host: 'https://cdn.example.test/e', animated: false, files: [{ name: '1x.webp', width: w, height: 28, isStatic: false }] });
const emotes = { KEKW: pic(), hat: pic(56) };

describe('ModifiedText', () => {
  it('draws modified emotes with their classes and a tooltip line of names', () => {
    const { container } = render(ModifiedText, { text: 'gg KEKW+w+f nope+w', emotes });
    const mod = container.querySelector('.mod.mod-w.mod-f') as HTMLElement;
    expect(mod).toBeTruthy();
    expect(mod.getAttribute('title')).toBe('KEKW\nWide, Flip');
    expect(mod.getAttribute('style')).toContain('--ew: 28px');
    expect(container.textContent).toContain('nope+w');
    expect(container.querySelectorAll('img')).toHaveLength(1);
  });

  it('stacks Over on the emote before it', () => {
    const { container } = render(ModifiedText, { text: 'KEKW hat+o', emotes });
    const stack = container.querySelector('.mod-stack')!;
    expect(stack.querySelectorAll('.mod')).toHaveLength(2);
    expect(stack.querySelector('.mod-over')?.getAttribute('title')).toBe('hat\nOver');
  });

  it('follows the channel setting', () => {
    const still = render(ModifiedText, { text: 'KEKW+w+s', emotes, mode: 'STILL' });
    expect(still.container.querySelector('.mod-s')).toBeNull();
    expect(still.container.querySelector('.mod-w')).toBeTruthy();
    const off = render(ModifiedText, { text: 'KEKW+w', emotes, mode: 'OFF' });
    expect(off.container.querySelector('img')).toBeNull();
  });
});
