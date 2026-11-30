// The admin account page's "Instant approval" toggle (ADR 0041, amendment 2): reads the flag,
// turns it on and off with uploads.grant_instant, and is read-only without it.
import { fireEvent, render, screen, waitFor } from '@testing-library/svelte';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import InstantApprovalFlag from './InstantApprovalFlag.svelte';

const { gql, perms } = vi.hoisted(() => ({ gql: vi.fn(), perms: new Set<string>() }));
vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$lib/api', async (orig) => ({ ...(await orig<typeof import('$lib/api')>()), gql: (...a: unknown[]) => gql(...a), onSignedOut: () => () => {} }));
vi.mock('$lib/tool/session.svelte', async (orig) => ({ ...(await orig<typeof import('$lib/tool/session.svelte')>()), can: (p: string) => perms.has(p) }));

const flag = (enabled: boolean) => ({ accountId: 'A', enabled, since: enabled ? '2026-11-30T10:00:00Z' : null, by: enabled ? 'STAFF' : null });

beforeEach(() => {
  gql.mockReset();
  perms.clear();
});

describe('the Instant approval toggle', () => {
  it('turns the flag on and off with uploads.grant_instant', async () => {
    perms.add('uploads.grant_instant');
    let on = false;
    gql.mockImplementation(async (doc: unknown, v: { enabled?: boolean }) => {
      if (String(doc).includes('setInstantApproval')) {
        on = !!v.enabled;
        return { setInstantApproval: flag(on) };
      }
      return { accountInstantApproval: flag(on) };
    });
    const onchange = vi.fn();
    render(InstantApprovalFlag, { accountId: 'A', onchange });
    const box = (await screen.findByTestId('instant-approval-flag')) as HTMLInputElement;
    expect(box.checked).toBe(false);
    expect(box.disabled).toBe(false);
    await fireEvent.click(box);
    await waitFor(() => expect(gql).toHaveBeenCalledWith(expect.anything(), { accountId: 'A', enabled: true }));
    await waitFor(() => expect(box.checked).toBe(true));
    expect(onchange).toHaveBeenCalledOnce();
    expect(screen.getByText(/^Since/)).toBeTruthy();
    await fireEvent.click(box);
    await waitFor(() => expect(gql).toHaveBeenCalledWith(expect.anything(), { accountId: 'A', enabled: false }));
    await waitFor(() => expect(box.checked).toBe(false));
  });

  it('is read-only for staff who only read karma', async () => {
    perms.add('users.karma');
    gql.mockResolvedValue({ accountInstantApproval: flag(true) });
    render(InstantApprovalFlag, { accountId: 'A' });
    const box = (await screen.findByTestId('instant-approval-flag')) as HTMLInputElement;
    expect(box.checked).toBe(true);
    expect(box.disabled).toBe(true);
    expect(screen.getByText(/Needs Grant instant approval to change/)).toBeTruthy();
  });
});
