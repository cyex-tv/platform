// The overview's figures: a failed request ends in a dash and a retry, not a skeleton for ever.
import { fireEvent, render, screen } from '@testing-library/svelte';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import Page from './+page.svelte';

const { gql } = vi.hoisted(() => ({ gql: vi.fn() }));
vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$lib/api', async (orig) => ({ ...(await orig<typeof import('$lib/api')>()), gql: (...a: unknown[]) => gql(...a), onSignedOut: () => () => {} }));
vi.mock('$lib/tool/session.svelte', async (orig) => ({ ...(await orig<typeof import('$lib/tool/session.svelte')>()), can: () => true }));
vi.mock('$lib/tool/notices.svelte', async (orig) => ({ ...(await orig<typeof import('$lib/tool/notices.svelte')>()), fail: vi.fn() }));

beforeEach(() => {
  gql.mockReset();
});

describe('admin overview', () => {
  it('a failed counts request shows an error with a retry, and the retry fills the figures', async () => {
    let counts = 0;
    gql.mockImplementation(async (doc: unknown) => {
      const text = String(doc);
      if (text.includes('query AdminCounts')) {
        if (counts++ === 0) throw new Error('down');
        return { reviewQueue: { total: 4, counts: { personal: 0 } }, reportQueue: { total: 2 } };
      }
      if (text.includes('query AdminOrders')) return { orders: { items: [] } };
      return new Promise(() => {});
    });
    const { container } = render(Page);
    await screen.findByText(/Couldn’t load the review and report counts/);
    expect(container.querySelectorAll('.ph.ui-skeleton').length).toBe(0);
    await fireEvent.click(screen.getByRole('button', { name: 'Try again' }));
    await vi.waitFor(() => expect(screen.queryByText(/Couldn’t load/)).toBeNull());
  });
});
