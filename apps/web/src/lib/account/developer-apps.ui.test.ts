// Settings → Developers → Apps: Register and Edit open the form in a dialog, so the page under it
// doesn't move, and saving closes it and updates the list.
import { render, screen, waitFor, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it, vi } from 'vitest';

const gql = vi.hoisted(() => vi.fn());
const may = vi.hoisted(() => ({ register: true }));
vi.mock('$lib/tool/session.svelte', async (orig) => ({ ...(await orig<typeof import('$lib/tool/session.svelte')>()), can: () => may.register }));
vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$lib/api', async (orig) => ({ ...(await orig<typeof import('$lib/api')>()), gql: (...a: unknown[]) => gql(...a), onSignedOut: () => () => {} }));

import DeveloperAppsPanel from './DeveloperAppsPanel.svelte';

const app = { id: 'A1', clientId: 'cyex_app_abc', name: 'Stream helper', description: null, homepage: null, scopes: ['sets.emotes'], deviceSignIn: true, redirectPath: null, redirectUris: [], createdAt: '2026-12-01T12:00:00Z', updatedAt: '2026-12-01T12:00:00Z', revokedAt: null, revokedReason: null, blockedScopes: [] as string[] };
const dialog = () => document.querySelector('dialog') as HTMLDialogElement;

beforeEach(() => {
  may.register = true;
  gql.mockReset();
  HTMLDialogElement.prototype.showModal = function (this: HTMLDialogElement) { this.setAttribute('open', ''); };
  HTMLDialogElement.prototype.close = function (this: HTMLDialogElement) { this.removeAttribute('open'); this.dispatchEvent(new Event('close')); };
});

describe('the developer apps panel', () => {
  it('registers an app in a dialog', async () => {
    gql.mockImplementation(async (doc: unknown, vars: { input?: { name: string } }) =>
      String(doc).includes('createApp') ? { createApp: { ...app, id: 'A2', name: vars.input!.name } } : { myApps: [app] });
    const user = userEvent.setup();
    render(DeveloperAppsPanel);
    await screen.findByText('Stream helper');
    expect(dialog().hasAttribute('open')).toBe(false);
    await user.click(screen.getByRole('button', { name: 'Register an app' }));
    expect(dialog().hasAttribute('open')).toBe(true);
    const form = within(dialog());
    expect(form.getByLabelText('See what editors may do in channels you manage')).toBeTruthy();
    await user.type(form.getByLabelText('Name'), 'Chat bot');
    // A code can be started by anyone who knows the client ID, so a new app has it only when its developer turns it on.
    const device = form.getByLabelText(/Device sign-in/) as HTMLInputElement;
    expect(device.checked).toBe(false);
    await user.click(form.getByRole('button', { name: 'Register app' }));
    expect((await form.findByRole('alert')).textContent).toMatch(/Turn on device sign-in/);
    await user.click(device);
    await user.click(form.getByRole('button', { name: 'Register app' }));
    await waitFor(() => expect(dialog().hasAttribute('open')).toBe(false));
    expect(screen.getByText('Chat bot')).toBeTruthy();
    expect(gql.mock.calls.filter(([doc]) => String(doc).includes('createApp')).map(([, vars]) => vars.input.deviceSignIn)).toEqual([true]);
  });

  it('sends device sign-in as it is ticked, for a new app and one you have', async () => {
    const own = { ...app, redirectPath: '/callback' };
    gql.mockImplementation(async (doc: unknown, vars: { input?: { name: string; deviceSignIn: boolean } }) => {
      const q = String(doc);
      if (q.includes('createApp')) return { createApp: { ...own, ...vars.input, id: 'A2' } };
      return q.includes('updateApp') ? { updateApp: { ...own, ...vars.input } } : { myApps: [own] };
    });
    const user = userEvent.setup();
    render(DeveloperAppsPanel);
    const box = () => within(dialog()).getByLabelText(/Device sign-in/) as HTMLInputElement;
    const send = async (button: string) => {
      await user.click(within(dialog()).getByRole('button', { name: button }));
      await waitFor(() => expect(dialog().hasAttribute('open')).toBe(false));
    };
    const sent = () => gql.mock.calls.filter(([doc]) => /createApp|updateApp/.test(String(doc))).map(([, vars]) => vars.input.deviceSignIn);

    // One you have opens as it is, and saves what is ticked then.
    await user.click(await screen.findByRole('button', { name: 'Edit Stream helper' }));
    expect(box().checked).toBe(true);
    await user.click(box());
    await send('Save');
    expect(sent()).toEqual([false]);

    // A new one starts without it; left alone, it is sent as off.
    await waitFor(() => expect((within(dialog()).getByRole('button', { name: 'Save', hidden: true }) as HTMLButtonElement).disabled).toBe(false), { timeout: 2000 });
    await user.click(screen.getByRole('button', { name: 'Register an app' }));
    expect(box().checked).toBe(false);
    await user.type(within(dialog()).getByLabelText('Name'), 'Chat bot');
    await user.type(within(dialog()).getByLabelText(/^Redirect path/), '/callback');
    await send('Register app');
    expect(sent()).toEqual([false, false]);
  });

  it('says so when a role takes registering away; the apps stay editable', async () => {
    may.register = false;
    gql.mockResolvedValue({ myApps: [app] });
    render(DeveloperAppsPanel);
    await screen.findByText('Stream helper');
    expect((screen.getByRole('button', { name: 'Register an app' }) as HTMLButtonElement).disabled).toBe(true);
    expect(screen.getByText(/can’t register new apps/)).toBeTruthy();
    expect((screen.getByRole('button', { name: 'Edit Stream helper' }) as HTMLButtonElement).disabled).toBe(false);
  });

  it('edits an app with its own values, and keeps the dialog open on a problem', async () => {
    gql.mockImplementation(async () => ({ myApps: [app] }));
    const user = userEvent.setup();
    render(DeveloperAppsPanel);
    await user.click(await screen.findByRole('button', { name: 'Edit Stream helper' }));
    const form = within(dialog());
    const name = form.getByLabelText('Name') as HTMLInputElement;
    expect(name.value).toBe('Stream helper');
    await user.clear(name);
    await user.click(form.getByRole('button', { name: 'Save' }));
    expect(await form.findByRole('alert')).toBeTruthy();
    expect(dialog().hasAttribute('open')).toBe(true);
    expect(gql).toHaveBeenCalledTimes(1);
  });

  it('says an app was revoked and why, and offers no way around it', async () => {
    gql.mockResolvedValue({ myApps: [{ ...app, revokedAt: '2026-12-26T12:00:00Z', revokedReason: 'Spams chats.' }] });
    render(DeveloperAppsPanel);
    expect(await screen.findByText('Revoked by staff')).toBeTruthy();
    expect(screen.getByText('Spams chats.')).toBeTruthy();
    for (const name of ['Edit Stream helper', 'Delete Stream helper']) expect(screen.queryByRole('button', { name })).toBeNull();
    expect((screen.getByRole('button', { name: 'Register an app' }) as HTMLButtonElement).disabled).toBe(true);
  });

  it('locks a scope staff removed, for this app and a new one', async () => {
    gql.mockResolvedValue({ myApps: [{ ...app, blockedScopes: ['cosmetics.select'] }] });
    const user = userEvent.setup();
    render(DeveloperAppsPanel);
    await user.click(await screen.findByRole('button', { name: 'Edit Stream helper' }));
    const box = () => within(dialog()).getByLabelText('Choose your cosmetics (removed by staff)') as HTMLInputElement;
    expect(box().disabled).toBe(true);
    await user.click(within(dialog()).getByRole('button', { name: 'Cancel' }));
    await user.click(screen.getByRole('button', { name: 'Register an app' }));
    expect(box().checked).toBe(false);
    expect(screen.queryByRole('button', { name: 'Delete Stream helper' })).toBeNull();
  });
});
