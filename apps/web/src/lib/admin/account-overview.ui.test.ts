import { render, screen } from '@testing-library/svelte';
import { describe, expect, it, vi } from 'vitest';
import AccountOverview from './AccountOverview.svelte';

const { gql } = vi.hoisted(() => ({ gql: vi.fn() }));
vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$lib/api', async (orig) => ({ ...(await orig<typeof import('$lib/api')>()), gql: (...a: unknown[]) => gql(...a), onSignedOut: () => () => {} }));

const props = (accountId: string) => ({
  accountId,
  createdAt: '',
  identities: [],
  status: null,
  roles: [],
  href: (t: string) => `/x?tab=${t}`,
  tabs: [],
  can: { uploads: true, reports: false, notes: false, sessions: false, karma: false },
});

describe('AccountOverview loading', () => {
  it('cancels the previous account’s requests, ignores their late answers, and cancels on destroy', async () => {
    const late: ((v: unknown) => void)[] = [];
    const sent: AbortSignal[] = [];
    const base = vi.spyOn(globalThis, 'fetch').mockImplementation((_u, init) => {
      sent.push((init as RequestInit).signal as AbortSignal);
      return new Promise(() => {});
    });
    gql.mockImplementation((_doc: unknown, vars: { accountId: string }, f: typeof fetch) => {
      void f('http://x', { signal: AbortSignal.timeout(60_000) });
      return new Promise((resolve) => late.push(() => resolve({ accountEmotes: { total: vars.accountId === 'A' ? 7 : 3 } })));
    });
    const view = render(AccountOverview, props('A'));
    expect(gql).toHaveBeenCalledTimes(1);
    expect(sent[0].aborted).toBe(false);

    await view.rerender(props('B'));
    expect(sent[0].aborted).toBe(true);
    expect(sent[1].aborted).toBe(false);

    // The first account answers late: its figure must not show.
    late[0](null);
    late[1](null);
    await screen.findByText('3');
    expect(screen.queryByText('7')).toBeNull();

    view.unmount();
    expect(sent[1].aborted).toBe(true);
    base.mockRestore();
  });
});
