// The admin rail's badges: whole thousands from 1.000 up (1.999 → 1k), the exact number for the
// tooltip and the screen reader.
import { fireEvent, render, screen } from '@testing-library/svelte';
import { createRawSnippet } from 'svelte';
import { describe, expect, it, vi } from 'vitest';
import AdminShell from './AdminShell.svelte';

vi.mock('$app/navigation', () => ({ goto: vi.fn(), beforeNavigate: vi.fn(), afterNavigate: vi.fn() }));
vi.mock('$app/state', () => ({ page: { url: new URL('http://localhost/admin'), params: {}, route: { id: '/' } } }));

const children = createRawSnippet(() => ({ render: () => '<p>page</p>' }));

describe('admin rail counts', () => {
  it('compacts big counts and keeps the exact number in the tooltip and for screen readers', () => {
    const groups = [{ items: [{ href: '/admin/review', label: 'Review', count: 1999 }, { href: '/admin/reports', label: 'Reports', count: 42 }] }];
    const { container } = render(AdminShell, { groups, children });
    const badges = [...container.querySelectorAll('.nav .n')].slice(0, 2).map((n) => [n.textContent, n.getAttribute('title')]);
    expect(badges).toEqual([['1k', '1.999'], ['42', '42']]);
    expect(screen.getAllByText(/, 1\.999/).length).toBeGreaterThan(0);
  });
});

describe('folding a group', () => {
  const groups = (at: string, count = 1) => [
    { toggle: { label: 'Cosmetics' }, items: [{ href: '/admin/badges', label: 'Badges', current: at === 'Badges', count }, { href: '/admin/paints', label: 'Paints', current: at === 'Paints' }] },
    { toggle: { label: 'Shop' }, items: [{ href: '/admin/orders', label: 'Orders', current: at === 'Orders' }] },
  ];
  const head = (name: RegExp) => screen.getAllByRole('button', { name })[0];
  const open = (name: RegExp) => head(name).getAttribute('aria-expanded');

  it('works while you are on one of its pages, marks its heading, and stays folded when the counts refresh', async () => {
    const { rerender } = render(AdminShell, { groups: groups('Badges'), children });
    await fireEvent.click(head(/Cosmetics/));
    expect(open(/Cosmetics/)).toBe('false');
    expect(screen.queryAllByRole('link', { name: /Badges/ })).toHaveLength(0);
    expect(screen.getByText('page')).toBeTruthy();
    expect(head(/has the page you are on/).classList.contains('here')).toBe(true);
    // The rows that are left can still be reached with Tab.
    expect(screen.getAllByRole('link', { name: 'Orders' })[0].tabIndex).toBe(0);
    await rerender({ groups: groups('Badges', 7), children });
    expect(open(/Cosmetics/)).toBe('false');
    await fireEvent.click(head(/Cosmetics/));
    expect(open(/Cosmetics/)).toBe('true');
  });

  it('opens again when you go to one of its pages', async () => {
    const { rerender } = render(AdminShell, { groups: groups('Orders'), children });
    await fireEvent.click(head(/Cosmetics/));
    expect(open(/Cosmetics/)).toBe('false');
    await rerender({ groups: groups('Paints'), children });
    expect(open(/Cosmetics/)).toBe('true');
  });
});
