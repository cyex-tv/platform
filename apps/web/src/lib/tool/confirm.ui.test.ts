import { render, screen } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { describe, expect, it, vi } from 'vitest';
import { bubbleText, chooseSide, placeBubble, visibleArea } from './confirm';
import Confirm from './Confirm.svelte';

describe('bubbleText', () => {
  it('reads the old confirm texts', () => {
    expect(bubbleText('Click again to delete', 'Delete')).toEqual({ action: 'Delete', note: '' });
    expect(bubbleText('Click again to disable all codes', 'Disable')).toEqual({ action: 'Disable all codes', note: '' });
    expect(bubbleText('Click again: 3 owners', 'Delete')).toEqual({ action: 'Delete', note: '3 owners' });
    expect(bubbleText('Click again', 'Delete')).toEqual({ action: 'Delete', note: '' });
    expect(bubbleText('Really?', 'Delete')).toEqual({ action: 'Really?', note: '' });
  });
});

describe('chooseSide', () => {
  const box = (left: number, top: number, w = 60, h = 28) => ({ left, top, right: left + w, bottom: top + h });
  const pick = (t: ReturnType<typeof box>, vw = 1280, vh = 800, rtl = false) => chooseSide(t, 100, 34, vw, vh, 8, 8, rtl);

  it('opens below when there is room', () => {
    expect(pick(box(600, 200))).toBe('below');
  });
  it('prefers the start side, then the end side, before flipping above', () => {
    expect(pick(box(600, 780))).toBe('start');
    expect(pick(box(20, 780))).toBe('end');
    expect(pick(box(1200, 780))).toBe('start');
    expect(pick(box(1200, 780), 1280, 800, true)).toBe('end');
    expect(pick(box(20, 780), 1280, 800, true)).toBe('start');
  });
  it('flips above only when neither side has room (phones)', () => {
    expect(chooseSide(box(60, 780, 60), 220, 34, 320, 800, 8, 8)).toBe('above');
  });
  it('skips a side that would sit on a neighbouring control', () => {
    const t = box(600, 780);
    const edit = box(520, 780, 60);
    expect(chooseSide(t, 100, 34, 1280, 800, 8, 8, false, [edit])).toBe('end');
    // Nothing free: the plain order still holds, and the bubble never covers its own trigger.
    const both = [edit, box(676, 780, 60), box(560, 740, 200, 30)];
    const p = placeBubble(t, 100, 34, 1280, 800, 8, 8, false, both);
    expect(p.side).toBe('start');
    expect(p.left + 100 <= t.left || p.left >= t.right || p.top + 34 <= t.top || p.top >= t.bottom).toBe(true);
  });
  it('falls back to the side with the most room and never picks a side that does not fit', () => {
    expect(chooseSide(box(10, 10, 300, 780), 120, 34, 320, 800, 8, 8)).not.toBe('start');
  });
});

describe('keeping the bubble inside', () => {
  const box = (left: number, top: number, w = 60, h = 32) => ({ left, top, right: left + w, bottom: top + h });
  const inside = (p: { left: number; top: number }, w: number, h: number, a: { left: number; top: number; right: number; bottom: number }, edge = 8) =>
    p.left >= a.left + edge && p.top >= a.top + edge && p.left + w <= a.right - edge && p.top + h <= a.bottom - edge;

  it('keeps an 8px margin from the window edges', () => {
    for (const t of [box(1200, 300, 70), box(2, 300), box(600, 2), box(600, 760), box(1210, 760, 60)]) {
      const p = placeBubble(t, 120, 32, 1270, 800, 8, 8);
      expect(inside(p, 120, 32, { left: 0, top: 0, right: 1270, bottom: 800 })).toBe(true);
    }
  });
  it('stays inside a scroll box that shows less than the window', () => {
    const area = visibleArea(1270, 800, [{ box: box(100, 100, 600, 400), x: true, y: true }], 120, 32, 8);
    expect(area).toEqual({ left: 100, top: 100, right: 700, bottom: 500 });
    const p = placeBubble(box(640, 300, 56), 120, 32, 1270, 800, 8, 8, false, [], area);
    expect(inside(p, 120, 32, area)).toBe(true);
  });
  it('falls back to the window on an axis where the box is too small', () => {
    const area = visibleArea(1270, 800, [{ box: box(100, 100, 60, 400), x: true, y: false }], 120, 32, 8);
    expect(area).toEqual({ left: 0, top: 0, right: 1270, bottom: 800 });
  });
  it('flips to the side with room when the box ends below the trigger', () => {
    const area = visibleArea(1270, 800, [{ box: box(100, 100, 600, 150), x: false, y: true }], 120, 32, 8);
    const p = placeBubble(box(300, 200, 60), 120, 32, 1270, 800, 8, 8, false, [], area);
    expect(p.side).not.toBe('below');
    expect(inside(p, 120, 32, area)).toBe(true);
  });
});

describe('Confirm', () => {
  const props = () => ({ label: 'Delete emote', confirm: 'Click again to delete', onconfirm: vi.fn() });

  it('asks in a bubble first and confirms only from there', async () => {
    const user = userEvent.setup();
    const p = props();
    render(Confirm, p);
    const button = screen.getByRole('button', { name: 'Delete emote' });
    await user.click(button);
    expect(p.onconfirm).not.toHaveBeenCalled();
    const bubble = await screen.findByRole('alertdialog');
    expect(bubble).toBeTruthy();
    // A second click on the same button doesn't confirm, it takes the bubble back.
    await user.click(button);
    expect(p.onconfirm).not.toHaveBeenCalled();
    expect(screen.queryByRole('alertdialog')).toBeNull();

    await user.click(button);
    await user.click(await screen.findByRole('button', { name: 'Delete' }));
    expect(p.onconfirm).toHaveBeenCalledTimes(1);
    expect(screen.queryByRole('alertdialog')).toBeNull();
    expect(document.activeElement).toBe(button);
  });

  it('a plain question uses the primary button, not the deletion tint', async () => {
    const user = userEvent.setup();
    render(Confirm, { label: 'Grant to 11', confirm: 'Click again to grant to 11 accounts', tone: 'plain' as const, onconfirm: vi.fn() });
    await user.click(screen.getByRole('button', { name: 'Grant to 11' }));
    const bubble = await screen.findByRole('alertdialog');
    expect(bubble.classList.contains('plain')).toBe(true);
    const yes = screen.getByRole('button', { name: 'Grant to 11 accounts' });
    expect(yes.classList.contains('primary')).toBe(true);
    expect(yes.classList.contains('danger')).toBe(false);
  });

  it('moves focus to the action, Enter confirms', async () => {
    const user = userEvent.setup();
    const p = props();
    render(Confirm, p);
    await user.click(screen.getByRole('button', { name: 'Delete emote' }));
    const yes = await screen.findByRole('button', { name: 'Delete' });
    await vi.waitFor(() => expect(document.activeElement).toBe(yes));
    await user.keyboard('{Enter}');
    expect(p.onconfirm).toHaveBeenCalledTimes(1);
  });

  it('isn’t answered by the key press that asked: a held Enter only opens it', async () => {
    const user = userEvent.setup();
    const p = props();
    render(Confirm, p);
    screen.getByRole('button', { name: 'Delete emote' }).focus();
    await user.keyboard('{Enter>5/}');
    const yes = await screen.findByRole('button', { name: 'Delete' });
    await vi.waitFor(() => expect(document.activeElement).toBe(yes));
    expect(p.onconfirm).not.toHaveBeenCalled();
    // Let go and pressed again, it answers.
    await user.keyboard('{Enter}');
    expect(p.onconfirm).toHaveBeenCalledTimes(1);
  });

  it('cancels on Escape (focus back) and on a click outside', async () => {
    const user = userEvent.setup();
    const p = props();
    render(Confirm, p);
    const button = screen.getByRole('button', { name: 'Delete emote' });
    await user.click(button);
    await screen.findByRole('alertdialog');
    await user.keyboard('{Escape}');
    expect(screen.queryByRole('alertdialog')).toBeNull();
    expect(document.activeElement).toBe(button);

    await user.click(button);
    await screen.findByRole('alertdialog');
    await user.click(document.body);
    expect(screen.queryByRole('alertdialog')).toBeNull();
    expect(p.onconfirm).not.toHaveBeenCalled();
  });

  it('does not open while busy', () => {
    render(Confirm, { ...props(), busy: true });
    expect((screen.getByRole('button', { name: 'Delete emote' }) as HTMLButtonElement).disabled).toBe(true);
  });
});
