// The inspector of a developer app (ADR 0100): each permission shows only its own controls, and the
// reason for a revoke is optional.
import { render, screen, waitFor, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it, vi } from 'vitest';

const gql = vi.hoisted(() => vi.fn());
const held = vi.hoisted(() => ({ list: [] as string[] }));
vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$lib/tool/session.svelte', async (orig) => ({ ...(await orig<typeof import('$lib/tool/session.svelte')>()), can: (p: string) => held.list.includes(p) }));
vi.mock('$lib/api', async (orig) => ({ ...(await orig<typeof import('$lib/api')>()), gql: (...a: unknown[]) => gql(...a), onSignedOut: () => () => {} }));

import DeveloperAppPanel from './DeveloperAppPanel.svelte';
import type { StaffApp } from './developer-apps';

const app = {
  id: 'A1', clientId: 'cyex_app_abc', name: 'Deck tool', description: null, homepage: null, owner: { id: 'O1', displayName: 'nora', avatar: null }, status: 'ACTIVE',
  scopes: ['sets.emotes', 'cosmetics.select'], blockedScopes: [], deviceSignIn: true, redirectPath: null, redirectUris: [], createdAt: '2026-12-01T12:00:00Z', updatedAt: '2026-12-01T12:00:00Z',
  lastUsedAt: null, users: 3, revokedAt: null, revokedReason: null, revokedBy: null,
} as unknown as StaffApp;
const stats = {
  users: 3, sessions: 4, activeWeek: 2, activeMonth: 3, countedFrom: '2026-12-25', days: [{ day: '2026-12-25', requests: 40, signIns: 3, refused: 1 }, { day: '2026-12-26', requests: 2, signIns: 0, refused: 0 }],
  scopes: [{ scope: 'sets.emotes', users: 3, uses: 12 }, { scope: 'cosmetics.select', users: 1, uses: 1 }],
};
const answer = (extra: Record<string, unknown> = {}) => gql.mockImplementation(async (doc: unknown) => (String(doc).includes('developerAppStats') ? { developerAppStats: stats } : extra));

beforeEach(() => {
  held.list = [];
  gql.mockReset();
  answer();
  HTMLDialogElement.prototype.showModal = function (this: HTMLDialogElement) { this.setAttribute('open', ''); };
  HTMLDialogElement.prototype.close = function (this: HTMLDialogElement) { this.removeAttribute('open'); this.dispatchEvent(new Event('close')); };
});

describe('a developer app’s inspector', () => {
  it('shows the numbers and no controls with apps.view alone', async () => {
    held.list = ['apps.view'];
    render(DeveloperAppPanel, { app, onchange: vi.fn() });
    expect(await screen.findByText('3 people, 12 calls')).toBeTruthy();
    expect(screen.getByText('1 person, 1 call')).toBeTruthy();
    expect(screen.getByText(/Counted since 2026\/12\/25/)).toBeTruthy();
    expect(screen.queryByRole('checkbox')).toBeNull();
    expect(screen.queryByRole('button', { name: 'Revoke app' })).toBeNull();
  });

  it('saves scopes with apps.scopes, never an empty list', async () => {
    held.list = ['apps.scopes'];
    const onchange = vi.fn();
    const after = { ...app, scopes: ['sets.emotes'], blockedScopes: ['cosmetics.select'] };
    answer({ setDeveloperAppScopes: after });
    const user = userEvent.setup();
    render(DeveloperAppPanel, { app, onchange });
    const save = screen.getByRole('button', { name: 'Save scopes' }) as HTMLButtonElement;
    expect(save.disabled).toBe(true);
    await user.click(screen.getByRole('checkbox', { name: /Choose your cosmetics/ }));
    expect(save.disabled).toBe(false);
    await user.click(screen.getByRole('checkbox', { name: /Manage emotes/ }));
    expect(save.disabled).toBe(true);
    expect(screen.getByText(/needs at least one scope/)).toBeTruthy();
    await user.click(screen.getByRole('checkbox', { name: /Manage emotes/ }));
    await user.click(save);
    await waitFor(() => expect(onchange).toHaveBeenCalledWith(after));
    expect(gql.mock.calls.find(([d]) => String(d).includes('setDeveloperAppScopes'))![1]).toEqual({ id: 'A1', scopes: ['sets.emotes'] });
    expect(screen.queryByRole('button', { name: 'Revoke app' })).toBeNull();
  });

  it('revokes with apps.revoke, without a reason too, and keeps the dialog open on a failure', async () => {
    held.list = ['apps.revoke'];
    const onchange = vi.fn();
    const user = userEvent.setup();
    let fails = true;
    gql.mockImplementation(async (doc: unknown) => {
      if (String(doc).includes('developerAppStats')) return { developerAppStats: stats };
      if (fails) throw new Error('This is your own app.');
      return { revokeDeveloperApp: { ...app, status: 'REVOKED', revokedAt: '2026-12-26T12:00:00Z' } };
    });
    render(DeveloperAppPanel, { app, onchange });
    expect(screen.queryByRole('checkbox')).toBeNull();
    await user.click(screen.getByRole('button', { name: 'Revoke app' }));
    const box = document.querySelector('dialog') as HTMLDialogElement;
    await user.click(within(box).getByRole('button', { name: 'Revoke app' }));
    expect(await within(box).findByText('This is your own app.')).toBeTruthy();
    expect(box.hasAttribute('open')).toBe(true);
    fails = false;
    await user.click(within(box).getByRole('button', { name: 'Revoke app' }));
    await waitFor(() => expect(onchange).toHaveBeenCalled());
    expect(gql.mock.calls.filter(([d]) => String(d).includes('revokeDeveloperApp')).at(-1)![1]).toEqual({ id: 'A1', reason: null });
    expect(box.hasAttribute('open')).toBe(false);
  });
});
