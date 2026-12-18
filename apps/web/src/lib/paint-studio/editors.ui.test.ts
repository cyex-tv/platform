import { fireEvent, render, screen, within } from '@testing-library/svelte';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import type { Stop } from './format';
import PaintStudio from './PaintStudio.svelte';
import Stops from './ui/Stops.svelte';

vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$app/navigation', () => ({ beforeNavigate: () => {}, goto: vi.fn(), afterNavigate: () => {} }));
vi.mock('$app/state', () => ({ page: { url: new URL('http://localhost/me/paints') } }));

beforeEach(() => {
  URL.createObjectURL = () => 'blob:x';
  URL.revokeObjectURL = () => {};
});

const three: Stop[] = [
  { at: 0, color: '#FF0000' },
  { at: 0.5, color: '#00FF00' },
  { at: 1, color: '#0000FF' },
];
const last = (fn: ReturnType<typeof vi.fn>) => fn.mock.calls.at(-1)?.[0] as Stop[];

describe('the stops editor', () => {
  it('moves a stop with the arrow keys, 10% with Shift', async () => {
    const onchange = vi.fn();
    const { unmount } = render(Stops, { stops: three, onchange });
    const middle = screen.getByRole('slider', { name: 'Stop 2' });
    await fireEvent.keyDown(middle, { key: 'ArrowRight', shiftKey: true });
    expect(last(onchange).map((s) => s.at)).toEqual([0, 0.6, 1]);
    await fireEvent.keyDown(middle, { key: 'ArrowLeft' });
    expect(last(onchange)[1].at).toBe(0.49);
    unmount();
  });

  it('keeps the list in order when a stop passes its neighbour', async () => {
    const onchange = vi.fn();
    const { unmount } = render(Stops, { stops: three, onchange });
    await fireEvent.keyDown(screen.getByRole('slider', { name: 'Stop 3' }), { key: 'Home' });
    expect(last(onchange).map((s) => s.color)).toEqual(['#FF0000', '#0000FF', '#00FF00']);
    unmount();
  });

  it('removes a stop with Delete, but never below the minimum', async () => {
    const onchange = vi.fn();
    const { unmount, rerender } = render(Stops, { stops: three, onchange });
    await fireEvent.keyDown(screen.getByRole('slider', { name: 'Stop 2' }), { key: 'Delete' });
    expect(last(onchange).map((s) => s.color)).toEqual(['#FF0000', '#0000FF']);
    onchange.mockClear();
    await rerender({ stops: [three[0], three[2]] });
    await fireEvent.keyDown(screen.getByRole('slider', { name: 'Stop 1' }), { key: 'Delete' });
    expect(onchange).not.toHaveBeenCalled();
    unmount();
  });

  it('shows the picked stop’s settings only', async () => {
    const { unmount } = render(Stops, { stops: three, onchange: () => {} });
    expect(screen.getByText('Stop 1')).toBeTruthy();
    await fireEvent.click(screen.getByRole('slider', { name: 'Stop 3' }));
    expect(screen.queryByText('Stop 1')).toBeNull();
    expect(screen.getByRole('textbox', { name: 'Stop 3 color: hex code' })).toBeTruthy();
    unmount();
  });
});

describe('undo and redo', { timeout: 20000 }, () => {
  it('steps back and forward through changes to the paint', async () => {
    const { unmount } = render(PaintStudio, { backend: null });
    const colours = () => screen.getAllByRole('slider', { name: /^Stop \d+$/ }).map((s) => s.getAttribute('aria-valuetext'));
    const undo = screen.getByRole('button', { name: 'Undo' }) as HTMLButtonElement;
    const redo = screen.getByRole('button', { name: 'Redo' }) as HTMLButtonElement;
    const before = colours();
    // the starting paint settles into the first state before any change counts
    await new Promise((r) => setTimeout(r, 450));
    await fireEvent.click(screen.getByRole('button', { name: 'Reverse' }));
    const after = colours();
    expect(after).not.toEqual(before);
    await vi.waitFor(() => expect(undo.disabled).toBe(false), { timeout: 2000 });
    await fireEvent.click(undo);
    await vi.waitFor(() => expect(colours()).toEqual(before));
    expect(redo.disabled).toBe(false);
    await fireEvent.click(redo);
    await vi.waitFor(() => expect(colours()).toEqual(after));
    expect(within(document.body).getByRole('button', { name: 'Redo' })).toHaveProperty('disabled', true);
    unmount();
  });
});
