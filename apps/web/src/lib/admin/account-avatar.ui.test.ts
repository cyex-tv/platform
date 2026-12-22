// An account's profile picture on its staff page (ADR 0051): Remove asks for a reason, Stop uploads
// takes a length and a reason, a running stop shows who, when and why with Lift, and staff without
// the permissions only read.
import { fireEvent, render, screen, waitFor, within } from '@testing-library/svelte';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import AccountAvatar from './AccountAvatar.svelte';

const { gql, perms } = vi.hoisted(() => ({ gql: vi.fn(), perms: new Set<string>() }));
vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$lib/api', async (orig) => ({ ...(await orig<typeof import('$lib/api')>()), gql: (...a: unknown[]) => gql(...a), onSignedOut: () => () => {} }));
vi.mock('$lib/tool/session.svelte', async (orig) => ({ ...(await orig<typeof import('$lib/tool/session.svelte')>()), can: (p: string) => perms.has(p) }));

const current = { id: 'P1', state: 'READY', error: null, animated: true, width: 512, height: 512, createdAt: '2026-11-28T10:00:00Z',
  files: { animated: true, animatedPreferred: true, staticUrl: 'https://cdn.test/s.webp', animatedUrl: 'https://cdn.test/a.webp', sizes: [] } };
const restriction = { id: 'R1', until: '2026-12-24T12:00:00Z', reason: 'Impersonation', createdAt: '2026-12-01T09:00:00Z', createdBy: { id: 'S1', displayName: 'staffer' } };
const info = (over: Record<string, unknown> = {}) => ({ current, shown: true, pictures: 3, restriction: null, ...over });

beforeEach(() => {
  gql.mockReset();
  perms.clear();
  HTMLDialogElement.prototype.showModal = function (this: HTMLDialogElement) { this.setAttribute('open', ''); };
  HTMLDialogElement.prototype.close = function (this: HTMLDialogElement) { this.removeAttribute('open'); this.dispatchEvent(new Event('close')); };
});

describe('the staff profile picture controls', () => {
  it('removes the picture with a required reason', async () => {
    perms.add('avatars.remove');
    let removed = false;
    gql.mockImplementation(async (doc: unknown) => {
      if (String(doc).includes('removeAccountAvatar')) {
        removed = true;
        return { removeAccountAvatar: true };
      }
      return { accountAvatar: removed ? info({ current: null, pictures: 2 }) : info() };
    });
    render(AccountAvatar, { accountId: 'A', name: 'quietoak' });
    expect(await screen.findByText('Custom picture')).toBeTruthy();
    expect((screen.getByRole('switch', { name: 'Block picture uploads' }) as HTMLInputElement).disabled).toBe(true);
    await fireEvent.click(screen.getByRole('button', { name: 'Remove picture' }));
    const dialog = document.querySelector('dialog.restrict') as HTMLDialogElement;
    expect(dialog.hasAttribute('open')).toBe(true);
    await fireEvent.input(dialog.querySelector('textarea') as HTMLElement, { target: { value: 'Breaks the rules' } });
    await fireEvent.click(within(dialog).getByRole('button', { name: 'Remove picture', hidden: true }));
    await waitFor(() => expect(gql).toHaveBeenCalledWith(expect.anything(), { accountId: 'A', reason: 'Breaks the rules' }));
    expect(await screen.findByText('No custom picture')).toBeTruthy();
  });

  it('shows a running stop with who, when and why, and lifts it', async () => {
    perms.add('avatars.restrict');
    gql.mockImplementation(async (doc: unknown) =>
      String(doc).includes('liftAvatarRestriction') ? { liftAvatarRestriction: info() } : { accountAvatar: info({ restriction }) },
    );
    render(AccountAvatar, { accountId: 'A', name: 'quietoak' });
    expect((await screen.findByTestId('avatar-restriction')).textContent).toMatch(/Impersonation/);
    expect(screen.getByText('staffer', { exact: false })).toBeTruthy();
    expect(screen.queryByRole('button', { name: 'Remove picture' })).toBeNull();
    const sw = screen.getByRole('switch', { name: 'Block picture uploads' }) as HTMLInputElement;
    expect(sw.checked).toBe(true);
    await fireEvent.click(sw);
    await waitFor(() => expect(gql).toHaveBeenCalledWith(expect.anything(), { accountId: 'A' }));
    await waitFor(() => expect(sw.checked).toBe(false));
  });

  it('only reads for staff without the permissions, and never on your own account', async () => {
    perms.add('users.view');
    gql.mockResolvedValue({ accountAvatar: info({ restriction }) });
    const one = render(AccountAvatar, { accountId: 'A', name: 'quietoak' });
    expect(await screen.findByText(/Needs Remove profile pictures or Restrict picture uploads/)).toBeTruthy();
    expect((screen.getByRole('switch', { name: 'Block picture uploads' }) as HTMLInputElement).disabled).toBe(true);
    one.unmount();
    perms.add('avatars.remove');
    perms.add('avatars.restrict');
    render(AccountAvatar, { accountId: 'ME', name: 'me', self: true });
    expect(await screen.findByText(/You can’t act on your own picture here/)).toBeTruthy();
    expect(screen.queryByRole('button', { name: 'Remove picture' })).toBeNull();
  });

  it('keeps the restrict dialog laid out: the Ends row and the message line are always there', async () => {
    perms.add('avatars.restrict');
    gql.mockResolvedValue({ accountAvatar: info() });
    const { container } = render(AccountAvatar, { accountId: 'A', name: 'quietoak' });
    await fireEvent.click(await screen.findByRole('switch', { name: 'Block picture uploads' }));
    const ends = container.ownerDocument.querySelector('.ui-field.until') as HTMLElement;
    expect(ends.getAttribute('aria-hidden')).toBe('true');
    expect(container.ownerDocument.querySelector('p.err[role="alert"]')).toBeTruthy();
    await fireEvent.change(screen.getAllByLabelText('Duration').find((e) => e.tagName === 'SELECT')!, { target: { value: 'custom' } });
    expect(ends.getAttribute('aria-hidden')).toBe('false');
  });
});
