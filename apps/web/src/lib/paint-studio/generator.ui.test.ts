import { fireEvent, render, screen, within } from '@testing-library/svelte';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import PaintStudio from './PaintStudio.svelte';

vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$app/navigation', () => ({ beforeNavigate: () => {}, goto: vi.fn(), afterNavigate: () => {} }));
vi.mock('$app/state', () => ({ page: { url: new URL('http://localhost/me/paints') } }));

beforeEach(() => {
  URL.createObjectURL = () => 'blob:x';
  URL.revokeObjectURL = () => {};
});

const tabs = () => within(screen.getByRole('radiogroup', { name: 'Paint creator' }));
const checked = () => tabs().getByRole('radio', { checked: true }).textContent?.trim();
const wait = { timeout: 10000 };

/** Opens the generator, waits for its first result, and asks to open it in the static editor. */
async function openGenerated() {
  await fireEvent.click(tabs().getByRole('radio', { name: 'Paint generator' }));
  const open = await screen.findByRole('button', { name: 'Open in static editor' }, wait);
  await vi.waitFor(() => expect((open as HTMLButtonElement).disabled).toBe(false), wait);
  await fireEvent.click(open);
}

describe('opening a generated paint', { timeout: 30000 }, () => {
  it('replaces an untouched paint without asking, even after switching editors', async () => {
    render(PaintStudio, { backend: null });
    await fireEvent.click(tabs().getByRole('radio', { name: 'Animated' }));
    await vi.waitFor(() => expect(checked()).toBe('Animated'), wait);
    await screen.findByRole('heading', { name: 'Start from' }, wait);
    await openGenerated();
    await vi.waitFor(() => expect(checked()).toBe('Static'), wait);
    expect(screen.queryByRole('button', { name: 'Replace unsaved paint' })).toBeNull();
  });

  it('asks before replacing a paint changed by hand', async () => {
    render(PaintStudio, { backend: null });
    const hex = await screen.findByRole('textbox', { name: 'Stop 1 color: hex code' }, wait);
    await fireEvent.input(hex, { target: { value: '#123456' } });
    await openGenerated();
    const replace = await screen.findByRole('button', { name: 'Replace unsaved paint' }, wait);
    expect(checked()).toBe('Paint generator');
    await fireEvent.click(replace);
    await vi.waitFor(() => expect(checked()).toBe('Static'), wait);
    expect((screen.getByRole('textbox', { name: 'Stop 1 color: hex code' }) as HTMLInputElement).value).not.toBe('#123456');
  });
});
