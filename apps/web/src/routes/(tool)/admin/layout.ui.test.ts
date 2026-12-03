// The admin gate: without admin permissions the page says so in its title, not "Loading…".
import { render, screen } from '@testing-library/svelte';
import { createRawSnippet } from 'svelte';
import { describe, expect, it, vi } from 'vitest';
import Layout from './+layout.svelte';

vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$app/state', () => ({ page: { url: new URL('http://localhost/admin'), params: {}, route: { id: '/' } } }));
vi.mock('$app/navigation', () => ({ goto: vi.fn(), beforeNavigate: vi.fn(), afterNavigate: vi.fn() }));
vi.mock('$lib/api', async (orig) => ({ ...(await orig<typeof import('$lib/api')>()), gql: vi.fn(async () => ({})), onSignedOut: () => () => {} }));
vi.mock('$lib/tool/session.svelte', async (orig) => ({
  ...(await orig<typeof import('$lib/tool/session.svelte')>()),
  session: { me: { id: 'A1', permissions: [], roles: [] }, known: true },
  isAdmin: () => false,
  can: () => false,
}));

describe('admin layout without access', () => {
  it('shows the no-access state and titles the page for it', async () => {
    render(Layout, { children: createRawSnippet(() => ({ render: () => '<p>admin page</p>' })) });
    expect(await screen.findByText('You don’t have access.')).toBeTruthy();
    expect(screen.queryByText('admin page')).toBeNull();
    expect(document.title).toBe('No access - Admin - cyex.tv');
  });
});
