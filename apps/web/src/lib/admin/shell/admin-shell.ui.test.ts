// The admin rail's badges: whole thousands from 1.000 up (1.999 → 1k), the exact number for the
// tooltip and the screen reader.
import { render, screen } from '@testing-library/svelte';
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
