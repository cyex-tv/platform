// "Give subscription" on the staff account page (subscriptions.grant, ADR 0055): days with a reason,
// no payment, the server's refusal in the dialog, and the periods list refreshed after it works.
import { fireEvent, render, screen, waitFor } from '@testing-library/svelte';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { ApiError } from '$lib/api';
import AccountBilling from './AccountBilling.svelte';

const { gql, perms, notify } = vi.hoisted(() => ({ gql: vi.fn(), perms: new Set<string>(), notify: vi.fn() }));
vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$lib/api', async (orig) => ({ ...(await orig<typeof import('$lib/api')>()), gql: (...a: unknown[]) => gql(...a), onSignedOut: () => () => {} }));
vi.mock('$lib/tool/session.svelte', async (orig) => ({ ...(await orig<typeof import('$lib/tool/session.svelte')>()), can: (p: string) => perms.has(p) }));
vi.mock('$lib/tool/notices.svelte', () => ({ notify: (...a: unknown[]) => notify(...a), fail: vi.fn() }));

const period = { id: 'P1', plan: 'MONTHLY', state: 'CURRENT', startsAt: '2026-12-04T10:00:00Z', endsAt: '2027-01-03T10:00:00Z', source: 'staff' };
let periods: unknown[] = [];

beforeEach(() => {
  gql.mockReset();
  notify.mockReset();
  perms.clear();
  periods = [];
  gql.mockImplementation(async (doc: unknown) => {
    const q = String(doc);
    if (q.includes('grantSubscription')) return { grantSubscription: period };
    if (q.includes('accountSubscriptionBilling')) return { accountSubscriptionBilling: { available: true, state: 'NONE', paidUntil: null, renewsAt: null, canManage: false, trial: false } };
    if (q.includes('accountSubscriptions')) return { accountSubscriptions: periods };
    if (q.includes('orders')) return { orders: { total: 0, items: [] } };
    return { accountSubscriptionPayments: [], accountSubscriptionGifts: [] };
  });
  HTMLDialogElement.prototype.showModal = function (this: HTMLDialogElement) { this.setAttribute('open', ''); };
  HTMLDialogElement.prototype.close = function (this: HTMLDialogElement) {
    this.removeAttribute('open');
    this.dispatchEvent(new Event('close'));
  };
});

const grantCalls = () => gql.mock.calls.filter((c) => String(c[0]).includes('grantSubscription'));
async function openDialog() {
  perms.add('subscriptions.grant');
  render(AccountBilling, { accountId: 'A1' });
  await fireEvent.click(await screen.findByRole('button', { name: 'Give subscription' }));
  return { days: screen.getByRole('textbox', { name: /Days/ }) as HTMLInputElement, reason: screen.getByRole('textbox', { name: /Reason/ }) as HTMLTextAreaElement, give: screen.getByRole('button', { name: 'Give' }) as HTMLButtonElement };
}

describe('give subscription', () => {
  it('is only offered with subscriptions.grant', async () => {
    perms.add('billing.view');
    render(AccountBilling, { accountId: 'A1' });
    await screen.findByText('No subscription periods.');
    expect(screen.queryByRole('button', { name: 'Give subscription' })).toBeNull();
  });

  it('says what it does, and needs days and a reason', async () => {
    const f = await openDialog();
    expect(screen.getByText('Added after any time they already have. No payment, no renewal.')).toBeTruthy();
    expect(f.give.disabled).toBe(true);
    await fireEvent.input(f.days, { target: { value: '3651' } });
    await fireEvent.input(f.reason, { target: { value: 'Contest prize' } });
    expect(f.give.disabled).toBe(true);
    expect(screen.getByRole('alert').textContent).toBe('Enter 1 to 3.650 days.');
    await fireEvent.input(f.days, { target: { value: '30' } });
    expect(f.give.disabled).toBe(false);
  });

  it('a quick pick fills the days', async () => {
    const f = await openDialog();
    await fireEvent.click(screen.getByRole('radio', { name: '90' }));
    expect(f.days.value).toBe('90');
  });

  it('gives, closes, says so and shows the new period in the list', async () => {
    const f = await openDialog();
    await fireEvent.input(f.days, { target: { value: '30' } });
    await fireEvent.input(f.reason, { target: { value: '  Contest prize ' } });
    periods = [period];
    await fireEvent.click(f.give);
    await waitFor(() => expect(grantCalls()).toHaveLength(1));
    expect(grantCalls()[0][1]).toEqual({ accountId: 'A1', days: 30, reason: 'Contest prize' });
    await waitFor(() => expect(notify).toHaveBeenCalledWith('Gave 30 days of subscription.'));
    expect(screen.queryByRole('textbox', { name: /Reason/ })).toBeNull();
    expect(await screen.findByText('staff')).toBeTruthy();
  });

  it('shows the server’s refusal in the dialog and stays open', async () => {
    const f = await openDialog();
    gql.mockImplementation(async (doc: unknown) => {
      if (String(doc).includes('grantSubscription')) throw new ApiError('limit', 'subscription_limit_reached');
      return {};
    });
    await fireEvent.input(f.days, { target: { value: '3650' } });
    await fireEvent.input(f.reason, { target: { value: 'More' } });
    await fireEvent.click(f.give);
    expect((await screen.findByRole('alert')).textContent).toMatch(/most time/);
    expect(notify).not.toHaveBeenCalled();
    expect(screen.getByRole('textbox', { name: /Reason/ })).toBeTruthy();
  });
});
