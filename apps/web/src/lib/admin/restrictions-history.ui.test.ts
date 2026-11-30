import { fireEvent, render, screen } from '@testing-library/svelte';
import { describe, expect, it, vi } from 'vitest';
import Restrictions from './Restrictions.svelte';

const { gql } = vi.hoisted(() => ({ gql: vi.fn() }));
vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$lib/api', async (orig) => ({ ...(await orig<typeof import('$lib/api')>()), gql: (...a: unknown[]) => gql(...a), onSignedOut: () => () => {} }));
const { held } = vi.hoisted(() => ({ held: { perms: ['users.restriction_history'] as string[] } }));
vi.mock('$lib/tool/session.svelte', async (orig) => ({ ...(await orig<typeof import('$lib/tool/session.svelte')>()), can: (p: string) => held.perms.includes(p) }));

const row = (i: number) => ({ id: `R${i}`, kind: 'UPLOADS', reason: `reason ${i}`, endsAt: null, createdBy: null, createdAt: '2026-11-01T10:00:00Z', liftedAt: '2026-11-02T10:00:00Z', liftedBy: null, active: false });
const status = { uploadsBlocked: false, ticketsBlocked: false, blocked: false };

describe('Restrictions history', () => {
  it('shows the first eight and lets staff show all of them', async () => {
    gql.mockResolvedValue({ accountRestrictions: Array.from({ length: 11 }, (_, i) => row(i)) });
    render(Restrictions, { accountId: 'A', status });
    await screen.findByText('reason 0');
    expect(screen.queryByText('reason 8')).toBeNull();
    await fireEvent.click(screen.getByRole('button', { name: 'Show all 11' }));
    expect(screen.getByText('reason 10')).toBeTruthy();
    await fireEvent.click(screen.getByRole('button', { name: 'Show fewer' }));
    expect(screen.queryByText('reason 10')).toBeNull();
  });

  it('has no button when everything already fits', async () => {
    gql.mockResolvedValue({ accountRestrictions: [row(1), row(2)] });
    render(Restrictions, { accountId: 'A', status });
    await screen.findByText('reason 1');
    expect(screen.queryByRole('button', { name: /Show all/ })).toBeNull();
  });

  it('counts down a running restriction and says how a past one ended', async () => {
    const soon = new Date(Date.now() + 52 * 3_600_000 + 60_000).toISOString();
    gql.mockResolvedValue({
      accountRestrictions: [
        { ...row(1), active: true, liftedAt: null, endsAt: soon },
        { ...row(2), active: true, liftedAt: null, endsAt: null },
        { ...row(3), endsAt: '2026-11-08T10:00:00Z', liftedAt: null },
        row(4),
      ],
    });
    render(Restrictions, { accountId: 'A', status });
    await screen.findByText('Ends in 2d 4h');
    // The dialog's duration choice is also called Permanent: look inside the history list.
    expect(document.querySelector('.rows .warn')?.textContent).toContain('Ends in');
    expect([...document.querySelectorAll('.rows .warn')].some((e) => e.textContent?.trim() === 'Permanent')).toBe(true);
    expect(document.querySelector('.rows .past')?.textContent).toBe('Expired');
    expect([...document.querySelectorAll('.rows .past')].map((e) => e.textContent)).toEqual(['Expired', 'Lifted']);
  });

  it('hides the history without users.restriction_history', async () => {
    held.perms = ['users.restrict'];
    gql.mockClear();
    gql.mockResolvedValue({ accountRestrictions: [row(1)] });
    render(Restrictions, { accountId: 'A', status });
    expect(screen.queryByText('History')).toBeNull();
    expect(screen.queryByText('reason 1')).toBeNull();
    expect(gql).not.toHaveBeenCalled();
    held.perms = ['users.restriction_history'];
  });
});
