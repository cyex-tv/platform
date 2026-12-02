import { cleanup, render, screen } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { afterEach, describe, expect, it, vi } from 'vitest';
import NotificationRow from './NotificationRow.svelte';
import NotificationList from './NotificationList.svelte';

const note = (read: boolean, id = 'n1', createdAt = '2026-11-16T23:10:00Z') => ({
  id,
  kind: 'emote.approved',
  payload: JSON.stringify({ name: `Kappa${id}`, emote_id: 'e1' }),
  createdAt,
  read,
});

vi.mock('$env/dynamic/public', () => ({ env: {} }));
afterEach(() => cleanup());

/** The row's structure as far as layout goes: every element with its classes, minus the state classes that only colour. */
function shape(root: Element): string {
  const colourOnly = new Set(['unread']);
  const walk = (el: Element): string => {
    if (el.matches('.sr-only, .mark')) return ''; // visually hidden text, and the button inside the fixed end slot: neither takes room
    const cls = [...el.classList].filter((c) => !colourOnly.has(c) && !c.startsWith('s-') && !c.startsWith('svelte-')).join('.');
    return `<${el.tagName.toLowerCase()}${cls ? '.' + cls : ''}>${[...el.children].map(walk).join('')}`;
  };
  return walk(root);
}

describe('NotificationRow mark as read', () => {
  it('has its own button on an unread one, which marks just that one and hands focus to the row', async () => {
    const onread = vi.fn();
    render(NotificationRow, { note: note(false), onread });
    const btn = screen.getByRole('button', { name: 'Mark as read' });
    await userEvent.setup().click(btn);
    expect(onread).toHaveBeenCalledOnce();
    expect(onread.mock.calls[0][0].id).toBe('n1');
    await vi.waitFor(() => expect(document.activeElement).toBe(screen.getByRole('link')));
  });

  it('has no button on a read one, or without onread', () => {
    render(NotificationRow, { note: note(true), onread: () => {} });
    expect(screen.queryByRole('button', { name: 'Mark as read' })).toBeNull();
    cleanup();
    render(NotificationRow, { note: note(false) });
    expect(screen.queryByRole('button', { name: 'Mark as read' })).toBeNull();
  });

  it('is one tab stop: the row; the button is reached with the arrow keys in a list', async () => {
    const onread = vi.fn();
    render(NotificationRow, { note: note(false), onread });
    const user = userEvent.setup();
    await user.tab();
    expect(document.activeElement).toBe(screen.getByRole('link'));
    expect(screen.getByRole('button', { name: 'Mark as read' }).tabIndex).toBe(-1);
    await user.tab();
    expect(document.activeElement).not.toBe(screen.getByRole('button', { name: 'Mark as read' }));
  });

  it('keeps the same structure and layout classes when it is read: only the colour changes', async () => {
    const { container, rerender } = render(NotificationRow, { note: note(false), onread: () => {} });
    const row = () => container.querySelector('[data-note-row]')!;
    const before = shape(row());
    expect(row().classList.contains('unread')).toBe(true);
    // The end slot (the dot) is there read or unread, so the text never gets wider or narrower.
    expect(row().querySelector('.end .dot')).not.toBeNull();
    await rerender({ note: note(true), onread: () => {} });
    expect(row().classList.contains('unread')).toBe(false);
    expect(shape(row())).toBe(before);
    expect(row().querySelector('.end .dot')).not.toBeNull();
  });

  it('shows how long ago in short, with the date and time as its title, and the whole sentence as the text’s title', () => {
    vi.useFakeTimers({ now: new Date('2026-11-17T01:10:00Z'), toFake: ['Date'] });
    const { container } = render(NotificationRow, { note: note(false) });
    const when = container.querySelector('time')!;
    expect(when.textContent).toBe('2h');
    expect(when.getAttribute('title')).toMatch(/^2026\/11\/1[67] \d\d:10$/);
    expect(container.querySelector('.txt')!.getAttribute('title')).toContain('Kappan1 was approved.');
    vi.useRealTimers();
  });

  it('with navigate off it is a button that only picks', async () => {
    const onpick = vi.fn();
    render(NotificationRow, { note: note(false), onpick, navigate: false, picked: true });
    expect(screen.queryByRole('link')).toBeNull();
    const btn = screen.getByRole('button');
    expect(btn.getAttribute('aria-current')).toBe('true');
    await userEvent.setup().click(btn);
    expect(onpick).toHaveBeenCalledOnce();
  });
});

describe('NotificationList', () => {
  const items = [note(false, 'a'), note(false, 'b'), note(true, 'c')];

  it('renders skeleton rows while loading, hidden from assistive tech, with a status', () => {
    const { container } = render(NotificationList, { items: null, placeholders: 6, hold: 362 });
    expect(container.querySelectorAll('li.ph')).toHaveLength(6);
    expect(container.querySelector('[data-note-row]')).toBeNull();
    const list = container.querySelector('ul')!;
    expect(list.getAttribute('aria-hidden')).toBe('true');
    expect(list.style.minHeight).toBe('362px');
    expect(screen.getByRole('status').textContent).toContain('Loading');
  });

  it('is one tab stop; arrows move between rows and reach Mark as read', async () => {
    const onread = vi.fn();
    const { container } = render(NotificationList, { items, onread });
    const mains = [...container.querySelectorAll<HTMLElement>('[data-note-main]')];
    expect(mains.map((m) => m.tabIndex)).toEqual([0, -1, -1]);
    expect([...container.querySelectorAll<HTMLElement>('a, button')].filter((e) => e.tabIndex >= 0)).toHaveLength(1);

    const user = userEvent.setup();
    await user.tab();
    expect(document.activeElement).toBe(mains[0]);
    await user.keyboard('{ArrowDown}');
    expect(document.activeElement).toBe(mains[1]);
    // The row with focus is now the list's tab stop.
    await vi.waitFor(() => expect(mains.map((m) => m.tabIndex)).toEqual([-1, 0, -1]));
    await user.keyboard('{ArrowRight}');
    expect(document.activeElement).toBe(mains[1].closest('[data-note-row]')!.querySelector('[data-note-mark]'));
    await user.keyboard('{ArrowLeft}');
    expect(document.activeElement).toBe(mains[1]);
    await user.keyboard('{End}');
    expect(document.activeElement).toBe(mains[2]);
    await user.keyboard('{ArrowDown}');
    expect(document.activeElement).toBe(mains[2]);
    await user.keyboard('{Home}');
    expect(document.activeElement).toBe(mains[0]);
    await user.tab();
    expect(container.contains(document.activeElement)).toBe(false);
  });

  it('groups by day only when there is something today and something earlier', () => {
    vi.useFakeTimers({ now: new Date(2026, 10, 20, 15, 0), toFake: ['Date'] });
    const today = new Date(2026, 10, 20, 9, 0).toISOString();
    const old = new Date(2026, 10, 12, 9, 0).toISOString();
    const { container } = render(NotificationList, { items: [note(false, 'a', today), note(true, 'b', old)] });
    expect([...container.querySelectorAll('.day')].map((d) => d.textContent)).toEqual(['Today', 'Earlier']);
    cleanup();
    const again = render(NotificationList, { items: [note(false, 'a', old), note(true, 'b', old)] });
    expect(again.container.querySelector('.day')).toBeNull();
    expect(again.container.querySelectorAll('[data-note-row]')).toHaveLength(2);
    vi.useRealTimers();
  });
});
