// An account's offline screen on its staff page (ADR 0093): remove with a reason and optionally a stop,
// a running stop with Lift, and staff without the permissions only read.
import { fireEvent, render, screen, waitFor, within } from '@testing-library/svelte';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import AccountOfflineScreen from './AccountOfflineScreen.svelte';

const { gql, perms } = vi.hoisted(() => ({ gql: vi.fn(), perms: new Set<string>() }));
vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$lib/api', async (orig) => ({ ...(await orig<typeof import('$lib/api')>()), gql: (...a: unknown[]) => gql(...a), onSignedOut: () => () => {} }));
vi.mock('$lib/tool/session.svelte', async (orig) => ({ ...(await orig<typeof import('$lib/tool/session.svelte')>()), can: (p: string) => perms.has(p) }));

const current = { id: 'S1', state: 'READY', progress: 100, errorCode: null, error: null, animated: true, width: 1920, height: 1080, durationMs: 3700, flashing: true,
  createdAt: '2026-12-21T10:00:00Z', posterUrl: 'https://media.test/p.webp', files: [] };
const restriction = { id: 'R1', until: '2027-01-15T12:00:00Z', reason: 'Another streamer’s clip', createdAt: '2026-12-22T09:00:00Z', createdBy: { id: 'A1', displayName: 'staffer' } };
const info = (over: Record<string, unknown> = {}) => ({ current, shown: true, screens: 3, restriction: null, ...over });
const sent = (name: string) => gql.mock.calls.filter(([doc]) => String(doc).includes(`mutation ${name}`)).map(([, v]) => v);
const opened = () => document.querySelector('dialog[open]') as HTMLDialogElement;

beforeEach(() => {
  perms.clear();
  gql.mockReset().mockImplementation(async (doc: unknown) => (String(doc).includes('mutation LiftOfflineScreenRestriction') ? { liftOfflineScreenRestriction: info() } : { accountOfflineScreen: info() }));
  HTMLDialogElement.prototype.showModal = function (this: HTMLDialogElement) { this.setAttribute('open', ''); };
  HTMLDialogElement.prototype.close = function (this: HTMLDialogElement) { this.removeAttribute('open'); this.dispatchEvent(new Event('close')); };
});

describe('the staff offline screen controls', () => {
  it('asks for a reason, removes, and stops uploads in the same go when ticked', async () => {
    perms.add('offline_screens.remove');
    perms.add('offline_screens.restrict');
    render(AccountOfflineScreen, { accountId: 'A', name: 'quietoak' });
    await fireEvent.click(await screen.findByRole('button', { name: 'Remove screen' }));
    const go = () => fireEvent.submit(opened().querySelector('form')!);
    await go();
    expect(within(opened()).getByText('Enter a reason.')).toBeTruthy();
    expect(sent('RemoveAccountOfflineScreen')).toEqual([]);
    await fireEvent.input(opened().querySelector('textarea')!, { target: { value: 'Advert' } });
    await fireEvent.click(opened().querySelector('input[type=checkbox]')!);
    await go();
    await waitFor(() => expect(sent('RestrictOfflineScreenUploads')).toHaveLength(1));
    expect(sent('RemoveAccountOfflineScreen')).toEqual([{ accountId: 'A', id: 'S1', reason: 'Advert' }]);
    expect(sent('RestrictOfflineScreenUploads')[0]).toMatchObject({ accountId: 'A', reason: 'Advert', removeCurrent: false, until: expect.any(String) });
    await waitFor(() => expect(opened()).toBeNull());
  });

  it('offers no stop to staff who may only remove', async () => {
    perms.add('offline_screens.remove');
    render(AccountOfflineScreen, { accountId: 'A', name: 'quietoak' });
    await fireEvent.click(await screen.findByRole('button', { name: 'Remove screen' }));
    expect(opened().querySelector('input[type=checkbox]')).toBeNull();
    expect((screen.getByRole('switch', { name: 'Block offline screen uploads' }) as HTMLInputElement).disabled).toBe(true);
  });

  it('shows a running stop with who and why, and lifts it', async () => {
    perms.add('offline_screens.restrict');
    gql.mockImplementation(async (doc: unknown) =>
      String(doc).includes('mutation LiftOfflineScreenRestriction') ? { liftOfflineScreenRestriction: info() } : { accountOfflineScreen: info({ restriction }) });
    render(AccountOfflineScreen, { accountId: 'A', name: 'quietoak' });
    expect(await screen.findByText(/Another streamer’s clip/)).toBeTruthy();
    expect(screen.getByText('staffer', { exact: false })).toBeTruthy();
    const sw = screen.getByRole('switch', { name: 'Block offline screen uploads' }) as HTMLInputElement;
    expect(sw.checked).toBe(true);
    await fireEvent.click(sw);
    await waitFor(() => expect(sent('LiftOfflineScreenRestriction')).toEqual([{ accountId: 'A' }]));
    await waitFor(() => expect(sw.checked).toBe(false));
  });

  it('never acts on your own account', async () => {
    perms.add('offline_screens.remove');
    perms.add('offline_screens.restrict');
    render(AccountOfflineScreen, { accountId: 'ME', name: 'me', self: true });
    expect(await screen.findByText('Offline screen set')).toBeTruthy();
    expect(screen.queryByRole('button', { name: 'Remove screen' })).toBeNull();
    expect((screen.getByRole('switch', { name: 'Block offline screen uploads' }) as HTMLInputElement).disabled).toBe(true);
  });
});
