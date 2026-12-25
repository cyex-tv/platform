import { fireEvent, render, screen } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { describe, expect, it } from 'vitest';
import { tipPlace } from './info-tip';
import InfoTip from './InfoTip.svelte';

const view = { width: 1000, height: 600 };
const tip = { width: 240, height: 60 };
const icon = (left: number, top: number) => ({ left, top, right: left + 24, bottom: top + 24, height: 24 });

describe('tipPlace', () => {
  it('stands right of the icon, centred on it', () => expect(tipPlace(icon(100, 200), tip, view)).toEqual({ left: 128, top: 182 }));
  it('goes under the icon where the right has no room, inside the window', () => {
    expect(tipPlace(icon(200, 200), tip, { width: 320, height: 600 })).toEqual({ left: 72, top: 228 });
  });
  it('goes over the icon at the bottom of a narrow window', () => {
    expect(tipPlace(icon(200, 560), tip, { width: 320, height: 600 })).toEqual({ left: 72, top: 496 });
  });
});

describe('InfoTip', () => {
  it('describes its button, and a tap shows and hides it', async () => {
    render(InfoTip, { label: 'Private', text: 'Only for your own channel.', id: 'p' });
    const b = screen.getByRole('button', { name: 'About Private' });
    expect(b.getAttribute('aria-describedby')).toBe('p');
    const text = document.getElementById('p')!;
    // Taps only: a mouse would also show it on hover.
    const tap = async () => {
      await fireEvent.pointerDown(b);
      await fireEvent.click(b);
    };
    await tap();
    expect(text.className).toContain('open');
    await tap();
    expect(text.className).not.toContain('open');
  });

  it('goes away on Escape without passing it on to the dialog', async () => {
    render(InfoTip, { label: 'Private', text: 'x', id: 'p' });
    await userEvent.setup().click(screen.getByRole('button'));
    const e = new KeyboardEvent('keydown', { key: 'Escape', bubbles: true, cancelable: true });
    await fireEvent(document.body, e);
    expect(document.getElementById('p')!.className).not.toContain('open');
    expect(e.defaultPrevented).toBe(true);
  });
});
