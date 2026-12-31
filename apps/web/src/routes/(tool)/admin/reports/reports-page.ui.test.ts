// The report queue's inspector: whose emotes share a reported file, and the ways a report on an emote can end.
// Taking it down names who else loses an emote; denying its listing or deleting it is about the reported emote alone.
import { cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

const gql = vi.hoisted(() => vi.fn());
vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$app/state', () => ({ page: { url: new URL('http://x/admin/reports?emote=E1'), params: {}, route: { id: '/' } } }));
vi.mock('$app/navigation', () => ({ goto: vi.fn(), afterNavigate: vi.fn(), beforeNavigate: vi.fn(), invalidateAll: vi.fn() }));
vi.mock('$lib/api', async (orig) => ({ ...(await orig<typeof import('$lib/api')>()), gql: (...a: unknown[]) => gql(...a), onSignedOut: () => () => {} }));

import { ApiError } from '$lib/api';
import { toasts } from '$lib/tool/notices.svelte';
import { session } from '$lib/tool/session.svelte';
import Page from './+page.svelte';

const nora = { id: 'U1', displayName: 'nora_byte' };
const mate = (id: string, name: string, owner: { id: string; displayName: string } | null, over = {}) => ({ id, name, state: 'APPROVED', deleted: false, owner, ...over });
const report = (over: Record<string, unknown> = {}, sameFile: unknown[] = []) => ({
  id: 'R1', kind: 'EMOTE', reason: 'The name is an insult.', reporterId: 'U9', state: 'OPEN', createdAt: '2026-12-20T10:00:00Z', picture: null, offlineScreen: null, sameFile,
  emote: {
    id: 'E1', name: 'pupHmm', state: 'PENDING', processing: 'READY', animated: false, tags: [], host: 'https://cdn.example/1', createdAt: '2026-12-01T12:00:00Z', channelCount: 2, visibility: 'UNLISTED',
    approvals: { publicListing: 'PENDING', personalUse: 'PENDING', listingRequested: true }, flags: { zeroWidth: false, private: false, wide: false }, deleted: null, files: [], owner: { ...nora, avatar: null }, ...over,
  },
});
let items: ReturnType<typeof report>[] = [];
const sent = () => gql.mock.calls.filter(([doc]) => String(doc).includes('mutation ResolveReport')).map(([, vars]) => vars);
const dialog = () => within(document.querySelector('dialog[open]') as HTMLElement);

function open(permissions: string[]) {
  session.me = { id: 'ME', permissions, identities: [], roles: [] } as unknown as typeof session.me;
  render(Page);
}

beforeEach(() => {
  toasts.length = 0;
  items = [report()];
  HTMLDialogElement.prototype.showModal = function (this: HTMLDialogElement) { this.setAttribute('open', ''); };
  HTMLDialogElement.prototype.close = function (this: HTMLDialogElement) { this.removeAttribute('open'); this.dispatchEvent(new Event('close')); };
  gql.mockReset().mockImplementation(async (doc: unknown, vars: { action: string }) => {
    if (String(doc).includes('query ReportQueue')) return { reportQueue: { items, total: items.length } };
    if (String(doc).includes('mutation ResolveReport')) {
      items = [];
      return { resolveReport: { id: 'R1', state: vars.action === 'DISMISS' ? 'DISMISSED' : 'ACTIONED' } };
    }
    return {};
  });
});
afterEach(cleanup);

describe('a file other accounts have too', () => {
  it('lists their emotes, and a takedown names whose go along', async () => {
    items = [report({}, [mate('E2', 'dogHmm', { id: 'U2', displayName: 'mintleaf' }), mate('E3', 'oldHmm', { id: 'U3', displayName: 'pixelmoth' }, { deleted: true })])];
    open(['emotes.takedown']);
    const list = await screen.findByRole('list', { name: 'Emotes made from the same file' });
    expect(within(list).getByRole('link', { name: 'dogHmm' }).getAttribute('href')).toBe('/emotes/E2');
    expect(within(list).getByText('mintleaf')).toBeTruthy();
    expect(within(list).getByText('Deleted')).toBeTruthy();
    await fireEvent.click(screen.getByRole('button', { name: 'Take down' }));
    expect(dialog().getByText(/Also takes down 2 emotes of other accounts made from the same file/).textContent).toMatch(/mintleaf.* and .*pixelmoth.*This can’t be undone\./);
  });

  it('isn’t mentioned when nobody else has it', async () => {
    open(['emotes.takedown']);
    await fireEvent.click(await screen.findByRole('button', { name: 'Take down' }));
    expect(screen.queryByText('Same file')).toBeNull();
    expect(dialog().queryByText(/Also takes down/)).toBeNull();
  });
});

describe('ending one emote alone', () => {
  it('denies its listing while it waits for review, after saying what happens', async () => {
    open(['emotes.review']);
    await fireEvent.click(await screen.findByRole('button', { name: 'Deny listing' }));
    const d = dialog();
    expect(d.getByRole('heading', { name: 'Deny the public listing of pupHmm' })).toBeTruthy();
    expect(d.getByText(/It stays unlisted: out of search.*isn’t blocked.*emotes other accounts made from it stay/)).toBeTruthy();
    expect(sent()).toEqual([]);
    await fireEvent.input(d.getByRole('textbox'), { target: { value: 'Rename it.' } });
    await fireEvent.click(d.getByRole('button', { name: 'Deny listing' }));
    await waitFor(() => expect(sent()).toEqual([{ id: 'R1', action: 'REJECT_EMOTE', note: 'Rename it.', seenName: 'pupHmm', seenTags: [] }]));
    await waitFor(() => expect(toasts.map((t) => t.text).join()).toMatch(/pupHmm.* stays unlisted\./));
  });

  it('doesn’t deny one that was renamed since, and shows it as it is now', async () => {
    const renamed = 'This emote was renamed since you opened it. Reload it to see its new name.';
    open(['emotes.review']);
    await fireEvent.click(await screen.findByRole('button', { name: 'Deny listing' }));
    items = [report({ name: 'dogHmm' })];
    gql.mockImplementation(async (doc: unknown) => {
      if (String(doc).includes('mutation ResolveReport')) throw new ApiError(renamed, 'not_pending');
      return { reportQueue: { items, total: items.length } };
    });
    await fireEvent.click(dialog().getByRole('button', { name: 'Deny listing' }));
    await waitFor(() => expect(document.querySelector('dialog[open]')).toBeNull());
    expect(toasts.map((t) => t.text)).toEqual([renamed]);
    expect(screen.getByRole('heading', { name: 'dogHmm' })).toBeTruthy();
    // Asked again, it goes by the new name.
    await fireEvent.click(screen.getByRole('button', { name: 'Deny listing' }));
    await fireEvent.click(dialog().getByRole('button', { name: 'Deny listing' }));
    await waitFor(() => expect(sent().map((v) => v.seenName)).toEqual(['pupHmm', 'dogHmm']));
  });

  it('deletes it with a reason, whatever state it is in', async () => {
    items = [report({ state: 'APPROVED' })];
    open(['emotes.delete_any', 'emotes.review']);
    await fireEvent.click(await screen.findByRole('button', { name: 'Delete' }));
    // Reviewed already: there is nothing left to deny.
    expect(screen.queryByRole('button', { name: 'Deny listing' })).toBeNull();
    const d = dialog();
    expect(d.getByText(/Deletes this emote alone and takes it out of every set.*restore it for 7 days/)).toBeTruthy();
    expect((d.getByRole('button', { name: 'Delete' }) as HTMLButtonElement).disabled).toBe(true);
    await fireEvent.input(d.getByRole('textbox'), { target: { value: 'Impersonates someone.' } });
    await fireEvent.click(d.getByRole('button', { name: 'Delete' }));
    await waitFor(() => expect(sent()).toEqual([{ id: 'R1', action: 'DELETE_EMOTE', note: 'Impersonates someone.' }]));
  });

  it('offers neither for one that is deleted already; a takedown still stops its file', async () => {
    items = [report({ deleted: { at: '2026-12-21T10:00:00Z' } })];
    open(['emotes.review', 'emotes.delete_any', 'emotes.takedown']);
    expect(await screen.findByRole('button', { name: 'Take down' })).toBeTruthy();
    for (const name of ['Deny listing', 'Delete']) expect(screen.queryByRole('button', { name })).toBeNull();
    expect(screen.getByText('Status').nextElementSibling!.textContent).toBe('Deleted');
    expect(screen.getByText(/^This emote was deleted on 2026\/12\/21\./).textContent).toContain('Take it down if nobody may upload its file again');
  });

  it('is only offered to those who may', async () => {
    open(['reports.manage']);
    expect(await screen.findByRole('button', { name: 'Dismiss' })).toBeTruthy();
    for (const name of ['Deny listing', 'Delete', 'Take down']) expect(screen.queryByRole('button', { name })).toBeNull();
  });
});
