import { fireEvent, render, screen } from '@testing-library/svelte';
import { describe, expect, it } from 'vitest';
import ColorPicker from './ColorPicker.svelte';

const props = (value: string | null) => ({ label: 'Color', text: value ?? '', value, presets: [{ name: 'Blue', hex: '#3b82f6' }, { name: 'Red', hex: '#e5484d' }] });
const hex = () => (screen.getByLabelText('Hex color') as HTMLInputElement).value;

describe('the colour picker', () => {
  it('moves strength and brightness with the arrow keys', async () => {
    render(ColorPicker, props('#808080'));
    const field = screen.getByRole('slider', { name: 'Strength and brightness' });
    expect(field.getAttribute('aria-valuetext')).toBe('Strength 0%, brightness 50%');
    await fireEvent.keyDown(field, { key: 'ArrowUp', shiftKey: true });
    expect(field.getAttribute('aria-valuetext')).toBe('Strength 0%, brightness 60%');
    expect(hex()).toBe('#9a9a9a');
  });

  it('the hue strip gives a clear colour from none, and keeps the shade of one that is set', async () => {
    const { rerender } = render(ColorPicker, props(null));
    await fireEvent.input(screen.getByRole('slider', { name: 'Hue' }), { target: { value: '120' } });
    expect(hex()).toBe('#37e637');
    await rerender(props('#800000'));
    await fireEvent.input(screen.getByRole('slider', { name: 'Hue' }), { target: { value: '240' } });
    expect(hex()).toBe('#000080');
  });

  it('marks the picked preset and clears', async () => {
    render(ColorPicker, props('#3b82f6'));
    expect(screen.getByRole('button', { name: 'Blue' }).getAttribute('aria-pressed')).toBe('true');
    expect(screen.getByRole('button', { name: 'Red' }).getAttribute('aria-pressed')).toBe('false');
    await fireEvent.click(screen.getByRole('button', { name: 'Clear' }));
    expect(hex()).toBe('');
    expect((screen.getByRole('button', { name: 'Clear' }) as HTMLButtonElement).disabled).toBe(true);
  });
});
