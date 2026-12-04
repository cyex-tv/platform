// The overview's figures: a failed request ends in a dash and a retry, not a skeleton for ever.
import { fireEvent, render, screen } from '@testing-library/svelte';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { ADMIN_COUNTS_KEY, type AdminCounts } from '$lib/admin/shell/counts';
import Page from './+page.svelte';

const { gql } = vi.hoisted(() => ({ gql: vi.fn() }));
vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$lib/api', async (orig) => ({ ...(await orig<typeof import('$lib/api')>()), gql: (...a: unknown[]) => gql(...a), onSignedOut: () => () => {} }));
vi.mock('$lib/tool/session.svelte', async (orig) => ({ ...(await orig<typeof import('$lib/tool/session.svelte')>()), can: () => true }));
vi.mock('$lib/tool/notices.svelte', async (orig) => ({ ...(await orig<typeof import('$lib/tool/notices.svelte')>()), fail: vi.fn() }));

beforeEach(() => {
  gql.mockReset();
  gql.mockImplementation(async (doc: unknown) => (String(doc).includes('query AdminOrders') ? { orders: { items: [] } } : new Promise(() => {})));
});

const withCounts = (counts: Partial<AdminCounts>) => new Map<unknown, unknown>([[ADMIN_COUNTS_KEY, { data: null, failed: false, reload: () => {}, ...counts }]]);

describe('admin overview', () => {
  it('failed counts (from the admin layout) show an error with a retry that asks the layout again', async () => {
    const reload = vi.fn();
    const { container } = render(Page, { context: withCounts({ failed: true, reload }) });
    await screen.findByText(/Couldn’t load the review and report counts/);
    expect(container.querySelectorAll('.ph.ui-skeleton').length).toBe(0);
    await fireEvent.click(screen.getByRole('button', { name: 'Try again' }));
    expect(reload).toHaveBeenCalled();
  });

  it('shows the layout’s counts without asking for them itself', async () => {
    render(Page, { context: withCounts({ data: { reviewQueue: { total: 4, counts: { personal: 0 } }, reportQueue: { total: 2 } } as AdminCounts['data'] }) });
    expect(await screen.findByText('waiting for a verdict')).toBeTruthy();
    expect(gql.mock.calls.some(([doc]) => String(doc).includes('query AdminCounts'))).toBe(false);
  });
});
