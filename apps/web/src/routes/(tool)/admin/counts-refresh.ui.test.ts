// The admin counts refresh on their own: every minute while the tab is visible, and when it comes back.
import { render } from '@testing-library/svelte';
import { createRawSnippet } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import Layout from './+layout.svelte';

const gqlMock = vi.hoisted(() => vi.fn(async () => ({})));
vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$app/state', () => ({ page: { url: new URL('http://localhost/admin'), params: {}, route: { id: '/' } } }));
vi.mock('$app/navigation', () => ({ goto: vi.fn(), beforeNavigate: vi.fn(), afterNavigate: vi.fn() }));
vi.mock('$lib/api', async (orig) => ({ ...(await orig<typeof import('$lib/api')>()), gql: gqlMock, onSignedOut: () => () => {} }));
vi.mock('$lib/tool/session.svelte', async (orig) => ({
  ...(await orig<typeof import('$lib/tool/session.svelte')>()),
  session: { me: { id: 'A1', permissions: ['emotes.review'], roles: [] }, known: true },
  isAdmin: () => true,
  can: () => true,
}));

const adminCountCalls = () => gqlMock.mock.calls.filter((c) => String((c as unknown[])[0]).includes('AdminCounts') || JSON.stringify((c as unknown[])[0]).includes('AdminCounts')).length;

describe('admin counts refresh', () => {
  beforeEach(() => {
    vi.useFakeTimers();
    gqlMock.mockClear();
  });
  afterEach(() => vi.useRealTimers());

  it('asks again every minute while the tab is visible, not while it is hidden', async () => {
    render(Layout, { children: createRawSnippet(() => ({ render: () => '<p>page</p>' })) });
    await vi.advanceTimersByTimeAsync(0);
    const first = adminCountCalls();
    expect(first).toBeGreaterThan(0);
    await vi.advanceTimersByTimeAsync(60_000);
    expect(adminCountCalls()).toBeGreaterThan(first);
    const second = adminCountCalls();
    vi.spyOn(document, 'visibilityState', 'get').mockReturnValue('hidden');
    await vi.advanceTimersByTimeAsync(60_000);
    expect(adminCountCalls()).toBe(second);
  });
});
