import { fireEvent, render, screen } from '@testing-library/svelte';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import AccountAddresses from './AccountAddresses.svelte';
import PossibleAlts from './PossibleAlts.svelte';
import RestrictedAddresses from './RestrictedAddresses.svelte';
import RestrictIpDialog from './RestrictIpDialog.svelte';
import { reasonText } from './ip-restrictions';

const { gql } = vi.hoisted(() => ({ gql: vi.fn() }));
vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$lib/api', async (orig) => ({ ...(await orig<typeof import('$lib/api')>()), gql: (...a: unknown[]) => gql(...a), onSignedOut: () => () => {} }));

const held = { id: 'R1', address: '203.0.113.7', kind: 'UPLOADS', reason: 'spam', endsAt: null, createdAt: '2026-12-20T10:00:00Z', createdBy: null };

beforeEach(() => {
  gql.mockReset();
  HTMLDialogElement.prototype.showModal = function () { this.setAttribute('open', ''); };
  HTMLDialogElement.prototype.close = function () { this.removeAttribute('open'); this.dispatchEvent(new Event('close')); };
});

describe('possible alts', () => {
  it('says what is shared in words', () => {
    const ip = { kind: 'ADDRESS' as const, address: '203.0.113.7' };
    expect(reasonText({ kind: 'BROWSER', sameDevice: false })).toBe('Same browser');
    expect(reasonText({ ...ip, sameDevice: true, accounts: 2 })).toBe('Same IP and browser version (203.0.113.7)');
    expect(reasonText({ ...ip, sameDevice: false, accounts: 14 })).toBe('Same IP (203.0.113.7, used by 14 accounts)');
  });

  it('links each account with how sure the match is', async () => {
    gql.mockResolvedValue({ linkedAccounts: [{ account: { id: 'B', displayName: 'Beta' }, confidence: 'STRONG', createdAt: '2026-12-01T10:00:00Z', blocked: true, uploadsBlocked: false, deleted: false,
      reasons: [{ kind: 'BROWSER', address: null, sameDevice: false, accounts: null, lastSeenAt: '2026-12-20T10:00:00Z' }] }] });
    render(PossibleAlts, { accountId: 'A' });
    expect((await screen.findByRole('link', { name: 'Beta' })).getAttribute('href')).toBe('/admin/users/B');
    expect(screen.getByText('Strong')).toBeTruthy();
    expect(screen.getByText('Blocked')).toBeTruthy();
  });

  it('says so when nothing is shared, and offers a retry on an error', async () => {
    gql.mockRejectedValueOnce(new Error('x')).mockResolvedValue({ linkedAccounts: [] });
    render(PossibleAlts, { accountId: 'A' });
    await fireEvent.click(await screen.findByRole('button', { name: 'Try again' }));
    expect(await screen.findByText(/No other account shares/)).toBeTruthy();
  });
});

describe('IP restrictions', () => {
  const row = { address: '203.0.113.7', firstSeenAt: '2026-12-01T10:00:00Z', lastSeenAt: '2026-12-20T10:00:00Z', accounts: 3, restrictions: [held] };

  it('has no Restrict button without the permission', async () => {
    gql.mockResolvedValue({ accountAddresses: [row] });
    const { rerender } = render(AccountAddresses, { accountId: 'A' });
    await screen.findByText('203.0.113.7');
    expect(screen.queryByRole('button', { name: /Restrict/ })).toBeNull();
    const onrestrict = vi.fn();
    await rerender({ onrestrict });
    await fireEvent.click(screen.getByRole('button', { name: 'Restrict 203.0.113.7' }));
    expect(onrestrict).toHaveBeenCalledWith('203.0.113.7', 3);
  });

  it('asks for a reason, then places what was picked', async () => {
    gql.mockResolvedValue({ placeIpRestriction: { ...held, kind: 'SIGN_IN' } });
    const onplaced = vi.fn();
    const { component } = render(RestrictIpDialog, { onplaced });
    component.open('203.0.113.7', 3);
    await screen.findByText(/Used by 3 accounts/);
    await fireEvent.click(screen.getByText('Full block'));
    await fireEvent.click(screen.getByText('Permanent', { selector: ':not(option)' }));
    const form = document.querySelector('dialog form') as HTMLFormElement;
    await fireEvent.submit(form);
    expect((await screen.findByRole('alert')).textContent).toContain('Enter a reason');
    expect(gql).not.toHaveBeenCalled();
    await fireEvent.input(screen.getByLabelText(/Reason/), { target: { value: ' spam ' } });
    await fireEvent.submit(form);
    await vi.waitFor(() => expect(onplaced).toHaveBeenCalledOnce());
    expect(gql.mock.calls[0][1]).toEqual({ input: { address: '203.0.113.7', kind: 'SIGN_IN', until: null, reason: 'spam' } });
  });

  it('lists every running one', async () => {
    gql.mockResolvedValue({ ipRestrictions: [held] });
    render(RestrictedAddresses, { onrestrict: vi.fn(), onlifted: vi.fn() });
    expect(await screen.findByText('203.0.113.7')).toBeTruthy();
    expect(screen.getByText('Permanent')).toBeTruthy();
    expect(screen.getByRole('button', { name: /Lift/ })).toBeTruthy();
  });
});
