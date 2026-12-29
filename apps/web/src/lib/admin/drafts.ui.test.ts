// What staff type belongs to the upload it was typed for: a denial's reason and a review note are gone
// when another upload is shown, and an answer that arrives late is kept with its own upload.
import { fireEvent, render, screen, waitFor } from '@testing-library/svelte';
import { beforeEach, describe, expect, it, vi } from 'vitest';

const gql = vi.hoisted(() => vi.fn());
vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$lib/api', async (orig) => ({ ...(await orig<typeof import('$lib/api')>()), gql: (...a: unknown[]) => gql(...a), onSignedOut: () => () => {} }));

import { toasts } from '$lib/tool/notices.svelte';
import { session } from '$lib/tool/session.svelte';
import ApprovalsPanel from './ApprovalsPanel.svelte';
import NoteList from './NoteList.svelte';

const upload = (id: string, name: string) => ({ id, name, state: 'APPROVED', approvals: { publicListing: 'APPROVED' as const, personalUse: 'PENDING' as const }, files: [] });
const A = upload('E1', 'pupHmm');
const B = upload('E2', 'catJAM');

beforeEach(() => {
  toasts.length = 0;
  gql.mockReset();
  session.me = { id: 'ME', permissions: ['emotes.review', 'emotes.review_personal'], identities: [], roles: [] } as unknown as typeof session.me;
});

describe('an upload’s denial', () => {
  it('is closed and empty when another upload is shown', async () => {
    const page = render(ApprovalsPanel, { emote: A });
    await fireEvent.click(screen.getAllByRole('button', { name: 'Deny' })[0]);
    await fireEvent.input(screen.getByRole('textbox'), { target: { value: 'Stolen from nora' } });
    await page.rerender({ emote: B });
    expect(screen.queryByRole('textbox')).toBeNull();
    expect(screen.queryByRole('button', { name: 'Deny public listing' })).toBeNull();
    await fireEvent.click(screen.getAllByRole('button', { name: 'Deny' })[0]);
    expect((screen.getByRole('textbox') as HTMLTextAreaElement).value).toBe('');
    expect(gql).not.toHaveBeenCalled();
  });

  it('stays while the same upload is read again', async () => {
    const page = render(ApprovalsPanel, { emote: A });
    await fireEvent.click(screen.getAllByRole('button', { name: 'Deny' })[0]);
    await fireEvent.input(screen.getByRole('textbox'), { target: { value: 'Stolen from nora' } });
    await page.rerender({ emote: { ...A } });
    expect((screen.getByRole('textbox') as HTMLTextAreaElement).value).toBe('Stolen from nora');
  });

  it('is saved on the upload it was sent for, whichever is shown when the answer comes', async () => {
    let answer!: (v: unknown) => void;
    gql.mockReturnValueOnce(new Promise((r) => (answer = r)));
    const onsaved = vi.fn();
    const page = render(ApprovalsPanel, { emote: A, onsaved });
    await fireEvent.click(screen.getAllByRole('button', { name: 'Deny' })[0]);
    await fireEvent.click(screen.getByRole('button', { name: 'Deny public listing' }));
    await page.rerender({ emote: B, onsaved });
    answer({ reviewApprovals: { failed: [] } });
    await waitFor(() => expect(onsaved).toHaveBeenCalledWith({ publicListing: 'DENIED', personalUse: 'PENDING' }, 'E1'));
    expect(gql.mock.calls[0][1].ids).toEqual(['E1']);
    // The one on screen keeps its own state.
    expect(screen.getByText('Approved')).toBeTruthy();
    expect(screen.queryByText('Denied')).toBeNull();
  });
});

describe('a decision on an emote that was renamed meanwhile', () => {
  it('says which name was on screen, and offers to read the emote again when that isn’t its name any more', async () => {
    gql.mockResolvedValue({ reviewApprovals: { done: [], failed: [{ id: 'E1', code: 'not_pending', message: 'This emote was renamed since you opened it. Reload it to see its new name.' }] } });
    const onsaved = vi.fn();
    const onreload = vi.fn();
    const page = render(ApprovalsPanel, { emote: A, onsaved, onreload });
    await fireEvent.click(screen.getByRole('button', { name: 'Approve' }));
    expect((await screen.findByRole('alert')).textContent).toMatch(/was renamed since you opened it/);
    expect(gql.mock.calls[0][1].seen).toEqual([{ id: 'E1', name: 'pupHmm' }]);
    expect(onsaved).not.toHaveBeenCalled();
    await fireEvent.click(screen.getByRole('button', { name: 'Reload it' }));
    expect(onreload).toHaveBeenCalledWith('E1');
    // Decided on its new name, the change goes through.
    gql.mockResolvedValue({ reviewApprovals: { done: ['E1'], failed: [] } });
    await page.rerender({ emote: { ...A, name: 'pupHmm2' }, onsaved, onreload });
    expect(screen.queryByRole('alert')).toBeNull();
    await fireEvent.click(screen.getByRole('button', { name: 'Approve' }));
    await waitFor(() => expect(onsaved).toHaveBeenCalled());
    expect(gql.mock.calls[1][1].seen).toEqual([{ id: 'E1', name: 'pupHmm2' }]);
  });
});

describe('a staff note', () => {
  const list = (key: string, over: Record<string, unknown> = {}) => ({
    key, load: async () => [], add: async (body: string) => ({ id: `N-${key}`, authorId: 'ME', body, createdAt: '2026-12-01T12:00:00Z' }), remove: async () => true, placeholder: 'Note', ...over,
  });
  const field = () => screen.getByRole('textbox', { name: 'Staff note' }) as HTMLTextAreaElement;

  it('being written goes when another upload is shown', async () => {
    const page = render(NoteList, list('E1'));
    await fireEvent.input(field(), { target: { value: 'Same as last week' } });
    await page.rerender(list('E2'));
    expect(field().value).toBe('');
  });

  it('saved late isn’t listed under the upload shown by then', async () => {
    let answer!: (v: unknown) => void;
    const page = render(NoteList, list('E1', { add: () => new Promise((r) => (answer = r)) }));
    await fireEvent.input(field(), { target: { value: 'For E1' } });
    await fireEvent.click(screen.getByRole('button', { name: 'Add note' }));
    await page.rerender(list('E2'));
    await fireEvent.input(field(), { target: { value: 'For E2' } });
    answer({ id: 'N1', authorId: 'ME', body: 'For E1', createdAt: '2026-12-01T12:00:00Z' });
    await waitFor(() => expect(toasts.map((t) => t.text)).toEqual(['Note saved.']));
    expect(await screen.findByText('No notes yet.')).toBeTruthy();
    expect(field().value).toBe('For E2');
  });
});
