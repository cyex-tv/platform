// Admin → Blocked files: the files takedowns blocked, found by a CDN address, and taken off the list by those
// who may, after saying what that does.
import { cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

const gql = vi.hoisted(() => vi.fn());
const state = vi.hoisted(() => ({ url: new URL('http://x/admin/blocked-files') }));
const nav = vi.hoisted(() => ({ goto: vi.fn() }));
vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$app/state', () => ({ page: { get url() { return state.url; }, params: {}, route: { id: '/' } } }));
vi.mock('$app/navigation', () => ({ goto: nav.goto, afterNavigate: vi.fn(), beforeNavigate: vi.fn(), invalidateAll: vi.fn() }));
vi.mock('$lib/api', async (orig) => ({ ...(await orig<typeof import('$lib/api')>()), gql: (...a: unknown[]) => gql(...a), onSignedOut: () => () => {} }));

import { toasts } from '$lib/tool/notices.svelte';
import { session } from '$lib/tool/session.svelte';
import Page from './+page.svelte';

const sha = 'ab12cd34'.repeat(8);
const file = (over: Record<string, unknown> = {}) => ({ id: 'B1', sha256: sha, reason: 'takedown: Stolen art', emoteId: 'E1', emoteName: 'pupHmm', createdAt: '2026-12-20T10:00:00Z', createdBy: { id: 'S1', displayName: 'nora_byte' }, ...over });
let items: ReturnType<typeof file>[] = [];
const asked = () => gql.mock.calls.filter(([doc]) => String(doc).includes('query BlockedEmoteFiles')).map(([, vars]) => vars);
const lifted = () => gql.mock.calls.filter(([doc]) => String(doc).includes('mutation LiftEmoteFileBlock')).map(([, vars]) => vars);
const open = (...permissions: string[]) => {
  session.me = { id: 'ME', permissions, identities: [], roles: [] } as unknown as typeof session.me;
  render(Page);
};

beforeEach(() => {
  state.url = new URL('http://x/admin/blocked-files');
  nav.goto.mockReset();
  toasts.length = 0;
  items = [file(), file({ id: 'B2', sha256: null, emoteId: null, emoteName: null, createdBy: null })];
  HTMLDialogElement.prototype.showModal = function (this: HTMLDialogElement) { this.setAttribute('open', ''); };
  HTMLDialogElement.prototype.close = function (this: HTMLDialogElement) { this.removeAttribute('open'); this.dispatchEvent(new Event('close')); };
  gql.mockReset().mockImplementation(async (doc: unknown, vars: { id: string }) => {
    if (String(doc).includes('query BlockedEmoteFiles')) return { blockedEmoteFiles: { items, total: items.length } };
    const had = items.length;
    items = items.filter((b) => b.id !== vars.id);
    return { liftEmoteFileBlock: items.length < had };
  });
});
afterEach(cleanup);

describe('the blocked files', () => {
  it('say which emote each came from, why, and who blocked it', async () => {
    open('emotes.blocks_view');
    const row = (await screen.findByText(sha.slice(0, 12))).closest('tr')!;
    expect(within(row).getByRole('link', { name: 'pupHmm' }).getAttribute('href')).toBe('/emotes/E1');
    expect(within(row).getByText('Stolen art')).toBeTruthy();
    expect(within(row).getByText('nora_byte')).toBeTruthy();
    // An old entry has no hash, and its emote is gone.
    const old = screen.getByText('No hash').closest('tr')!;
    expect(within(old).getByText('Gone')).toBeTruthy();
    // Seeing the list isn't changing it.
    expect(screen.queryByRole('button', { name: /^Unblock/ })).toBeNull();
  });

  it('are taken off the list with a reason, after saying what that does', async () => {
    open('emotes.blocks_view', 'emotes.blocks_lift');
    await fireEvent.click(await screen.findByRole('button', { name: /^Unblock ab12cd34ab12/ }));
    const dialog = within(document.querySelector('dialog[open]') as HTMLElement);
    expect(dialog.getByText(/can be uploaded as an emote again\. Emotes that were taken down stay down\./)).toBeTruthy();
    // Not without a reason.
    expect((dialog.getByRole('button', { name: 'Unblock' }) as HTMLButtonElement).disabled).toBe(true);
    expect(lifted()).toEqual([]);
    await fireEvent.input(dialog.getByRole('textbox'), { target: { value: 'Their own art' } });
    await fireEvent.click(dialog.getByRole('button', { name: 'Unblock' }));
    await waitFor(() => expect(lifted()).toEqual([{ id: 'B1', reason: 'Their own art' }]));
    await waitFor(() => expect(screen.queryByText(sha.slice(0, 12))).toBeNull());
    expect(toasts.map((t) => t.text)).toEqual(['Unblocked. The file can be uploaded again.']);
  });

  it('are found by the address of the picture', async () => {
    state.url = new URL(`http://x/admin/blocked-files?q=${encodeURIComponent(`https://cdn.cyex.tv/emotes/${sha}/4x.webp`)}`);
    open('emotes.blocks_view');
    await screen.findByText(sha.slice(0, 12));
    expect(asked()).toEqual([{ sha256: sha, page: 1, perPage: 50 }]);
  });

  it('aren’t asked for with something that is no hash', async () => {
    state.url = new URL('http://x/admin/blocked-files?q=pupHmm');
    open('emotes.blocks_view');
    expect(await screen.findByText('No file hash in that.')).toBeTruthy();
    expect(asked()).toEqual([]);
  });

  it('stay shut without the permission, also for those who take emotes down', async () => {
    open('emotes.takedown', 'emotes.blocks_lift');
    expect(await screen.findByText('Access denied')).toBeTruthy();
    expect(asked()).toEqual([]);
  });
});
