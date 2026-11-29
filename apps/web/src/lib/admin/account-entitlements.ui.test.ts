import { fireEvent, render, screen } from '@testing-library/svelte';
import { describe, expect, it, vi } from 'vitest';
import AccountEntitlements from './AccountEntitlements.svelte';

const { gql } = vi.hoisted(() => ({ gql: vi.fn() }));
vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$lib/api', async (orig) => ({ ...(await orig<typeof import('$lib/api')>()), gql: (...a: unknown[]) => gql(...a), onSignedOut: () => () => {} }));

const grant = (o: Record<string, unknown>) => ({
  kind: 'BADGE', itemId: 'B1', itemName: 'Early', accountId: 'A', source: 'STAFF', reason: null, grantedBy: null, grantedAt: '2026-11-05T12:00:00Z',
  orderId: null, orderName: null, orderStatus: null, codeBatchId: null, codeBatchName: null, revokedAt: null, revokedBy: null, revokeReason: null, active: true, ...o,
});

describe('AccountEntitlements', () => {
  it('lists each item with how it is attached, and revokes only direct grants', async () => {
    gql.mockResolvedValue({
      entitlementGraph: [
        grant({ itemName: 'Early', reason: 'Beta tester' }),
        grant({ kind: 'PAINT', itemId: 'P1', itemName: 'Sunset', source: 'PURCHASE', orderName: 'Sunset pack' }),
        grant({ kind: 'ROLE', itemId: 'R1', itemName: 'Artist', source: 'STAFF' }),
        grant({ itemId: 'B2', itemName: 'Old', active: false, revokedAt: '2026-11-09T12:00:00Z' }),
      ],
    });
    render(AccountEntitlements, { accountId: 'A', mayRevoke: true });
    await screen.findByText('Early');
    expect(screen.getByText('Beta tester')).toBeTruthy();
    expect(screen.getByText('Purchased · Sunset pack')).toBeTruthy();
    // Only the staff-given badge is revocable: not the purchase, not the role, not the ended one.
    expect(screen.getAllByRole('button', { name: 'Revoke' })).toHaveLength(1);
    expect(screen.queryByText('Old')).toBeNull();
    await fireEvent.click(screen.getByText(/All time/));
    expect(screen.getByText('Old')).toBeTruthy();
  });

  it('offers no revoke without cosmetics.grant', async () => {
    gql.mockResolvedValue({ entitlementGraph: [grant({})] });
    render(AccountEntitlements, { accountId: 'A' });
    await screen.findByText('Early');
    expect(screen.queryByRole('button', { name: 'Revoke' })).toBeNull();
  });
});
