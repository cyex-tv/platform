import { fireEvent, render, screen, within } from '@testing-library/svelte';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import type { StudioBackend } from './backend';
import { blankPaint, type StudioPaint } from './format';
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

describe('saving from the generator', { timeout: 30000 }, () => {
  const fakeBackend = () => {
    const calls: { paint: StudioPaint; id: string | null }[] = [];
    const backend: StudioBackend = {
      listPaints: async () => [],
      save: async (paint, id) => (calls.push({ paint, id }), { id: `p${calls.length}`, paint, updatedAt: '2026-12-05T00:00:00Z', still: null }),
      uploadPicture: async () => ({ id: 'img', url: null, still: null }),
    };
    return { backend, calls };
  };
  const nameBox = () => screen.getByRole('textbox', { name: /Paint name/ }) as HTMLInputElement;

  it('saves the generated paint on show, not the editor’s, and then starts a new paint', async () => {
    const { backend, calls } = fakeBackend();
    render(PaintStudio, { backend });
    await fireEvent.input(nameBox(), { target: { value: 'Gift Ribbon' } });
    await fireEvent.click(tabs().getByRole('radio', { name: 'Paint generator' }));
    await screen.findByRole('button', { name: 'Open in static editor' }, wait);
    await fireEvent.click(screen.getByRole('button', { name: 'Save to cyex.tv' }));
    await vi.waitFor(() => expect(calls).toHaveLength(1), wait);
    expect(calls[0].id).toBeNull();
    expect(calls[0].paint.name).toBe('Gift Ribbon');
    expect(calls[0].paint.stops).not.toEqual(blankPaint().stops);
    // The tab stays; the next save is another new paint under its own name.
    expect(checked()).toBe('Paint generator');
    await vi.waitFor(() => expect(nameBox().value).toBe(''), wait);
    await fireEvent.input(nameBox(), { target: { value: 'Second' } });
    await fireEvent.click(screen.getByRole('button', { name: /Generate/ }));
    await fireEvent.click(screen.getByRole('button', { name: 'Save to cyex.tv' }));
    await vi.waitFor(() => expect(calls).toHaveLength(2), wait);
    expect(calls[1].id).toBeNull();
    expect(calls[1].paint.stops).not.toEqual(calls[0].paint.stops);
  });

  it('asks once more before a generated paint replaces work done in an editor', async () => {
    const { backend, calls } = fakeBackend();
    render(PaintStudio, { backend });
    await fireEvent.input(nameBox(), { target: { value: 'Mine' } });
    await fireEvent.input(await screen.findByRole('textbox', { name: 'Stop 1 color: hex code' }, wait), { target: { value: '#123456' } });
    await fireEvent.click(tabs().getByRole('radio', { name: 'Paint generator' }));
    await screen.findByRole('button', { name: 'Open in static editor' }, wait);
    await fireEvent.click(screen.getByRole('button', { name: 'Save to cyex.tv' }));
    await screen.findByText(/press Save again/);
    expect(calls).toHaveLength(0);
    await fireEvent.click(screen.getByRole('button', { name: 'Save to cyex.tv' }));
    await vi.waitFor(() => expect(calls).toHaveLength(1), wait);
  });

  it('shows the last 10 results and opens up to all of them', async () => {
    render(PaintStudio, { backend: null });
    await fireEvent.click(tabs().getByRole('radio', { name: 'Paint generator' }));
    await screen.findByRole('button', { name: 'Open in static editor' }, wait);
    for (let i = 0; i < 12; i++) await fireEvent.click(screen.getByRole('button', { name: /Generate/ }));
    const strip = () => within(screen.getByRole('list', { name: 'Generated paints' })).getAllByRole('button');
    expect(strip()).toHaveLength(10);
    await fireEvent.click(screen.getByRole('button', { name: 'Show all 13' }));
    expect(strip()).toHaveLength(13);
    await fireEvent.click(screen.getByRole('button', { name: 'Show the last 10' }));
    expect(strip()).toHaveLength(10);
  });
});
