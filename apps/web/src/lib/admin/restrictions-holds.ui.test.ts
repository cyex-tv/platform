import { fireEvent, render, screen } from '@testing-library/svelte';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import Restrictions from './Restrictions.svelte';

const { gql } = vi.hoisted(() => ({ gql: vi.fn() }));
vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$lib/api', async (orig) => ({ ...(await orig<typeof import('$lib/api')>()), gql: (...a: unknown[]) => gql(...a), onSignedOut: () => () => {} }));
vi.mock('$lib/tool/session.svelte', async (orig) => ({ ...(await orig<typeof import('$lib/tool/session.svelte')>()), can: () => true }));

const off = { uploadsBlocked: false, ticketsBlocked: false, bugReportsBlocked: false, blocked: false };
const held = { ...off, uploadsBlocked: true, uploadsBlockedUntil: '2026-12-01T10:00:00Z' };

describe('Restrictions as settings rows', () => {
  beforeEach(() => {
    gql.mockReset();
    gql.mockResolvedValue({ accountRestrictions: [] });
    HTMLDialogElement.prototype.showModal = vi.fn();
  });

  it('shows each restriction as a switch that is on while it holds', async () => {
    render(Restrictions, { accountId: 'A', status: held });
    await screen.findByText('Never restricted.');
    expect((screen.getByRole('switch', { name: 'Uploads' }) as HTMLInputElement).checked).toBe(true);
    expect((screen.getByRole('switch', { name: 'Whole account' }) as HTMLInputElement).checked).toBe(false);
    expect(screen.getByText(/Uploads restricted until/)).toBeTruthy();
  });

  it('has a switch for bug reports that follows its own hold', async () => {
    render(Restrictions, { accountId: 'A', status: { ...off, bugReportsBlocked: true, bugReportsBlockedUntil: '2026-12-20T10:00:00Z' } });
    await screen.findByText('Never restricted.');
    expect((screen.getByRole('switch', { name: 'Bug reports' }) as HTMLInputElement).checked).toBe(true);
    expect((screen.getByRole('switch', { name: 'Uploads' }) as HTMLInputElement).checked).toBe(false);
    expect(screen.getByText(/Bug reports restricted until/)).toBeTruthy();
  });

  it('lifts the bug report hold with its own kind', async () => {
    gql.mockImplementation(async (q: unknown, v: { kind?: string }) => (v?.kind ? { liftRestriction: off } : { accountRestrictions: [] }));
    render(Restrictions, { accountId: 'A', status: { ...off, bugReportsBlocked: true } });
    await screen.findByText('Never restricted.');
    await fireEvent.click(screen.getByRole('switch', { name: 'Bug reports' }));
    expect(gql.mock.calls.some((c) => c[1]?.kind === 'BUG_REPORTS' && c[1]?.accountId === 'A')).toBe(true);
  });

  it('turning a switch on asks for a reason and a length instead of restricting at once', async () => {
    render(Restrictions, { accountId: 'A', status: off });
    await screen.findByText('Never restricted.');
    await fireEvent.click(screen.getByRole('switch', { name: 'Uploads' }));
    expect(HTMLDialogElement.prototype.showModal).toHaveBeenCalledOnce();
    expect(gql).toHaveBeenCalledTimes(1); // only the history load
  });

  it('says who reads the reason: the account for uploads, only staff for the rest', async () => {
    render(Restrictions, { accountId: 'A', status: off });
    await screen.findByText('Never restricted.');
    for (const [name, hint] of [['Uploads', 'They see this reason in their notification.'], ['Bug reports', 'Visible to staff only.']]) {
      await fireEvent.click(screen.getByRole('switch', { name }));
      expect(document.getElementById('rd-reason-hint')!.textContent).toBe(hint);
    }
  });

  it('turning a switch off lifts the restriction', async () => {
    gql.mockImplementation(async (q: { definition?: unknown }, v: { kind?: string }) => (v?.kind ? { liftRestriction: off } : { accountRestrictions: [] }));
    render(Restrictions, { accountId: 'A', status: held });
    await screen.findByText('Never restricted.');
    await fireEvent.click(screen.getByRole('switch', { name: 'Uploads' }));
    expect(gql.mock.calls.some((c) => c[1]?.kind === 'UPLOADS' && c[1]?.accountId === 'A')).toBe(true);
  });

  it('keeps the switches off-limits on your own account', async () => {
    render(Restrictions, { accountId: 'A', status: off, self: true });
    await screen.findByText('Never restricted.');
    expect((screen.getByRole('switch', { name: 'Uploads' }) as HTMLInputElement).disabled).toBe(true);
    expect(screen.getByText('You can’t restrict your own account.')).toBeTruthy();
  });
  it('closing the dialog untouched does not ask, and asks once a reason is typed', async () => {
    HTMLDialogElement.prototype.showModal = function () { this.setAttribute('open', ''); };
    HTMLDialogElement.prototype.close = function () { this.removeAttribute('open'); this.dispatchEvent(new Event('close')); };
    render(Restrictions, { accountId: 'A', status: off });
    await screen.findByText('Never restricted.');
    await fireEvent.click(screen.getByRole('switch', { name: 'Uploads' }));
    const dialog = document.querySelector('dialog.restrict') as HTMLDialogElement;
    const esc = () => {
      const e = new Event('cancel', { cancelable: true });
      dialog.dispatchEvent(e);
      return e.defaultPrevented;
    };
    expect(esc()).toBe(false);
    expect(screen.queryByText('Discard your changes?')).toBeNull();
    await fireEvent.click(screen.getByRole('switch', { name: 'Uploads' }));
    await fireEvent.input(dialog.querySelector('textarea, input[type="text"]') as HTMLElement, { target: { value: 'spam' } });
    expect(esc()).toBe(true);
    await screen.findByText('Discard your changes?');
  });
});
