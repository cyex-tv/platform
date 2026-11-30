import { fireEvent, render, screen } from '@testing-library/svelte';
import { describe, expect, it, vi } from 'vitest';
import type { EmoteFieldsFragment } from '$lib/gql/graphql';
import ReviewInspector from './ReviewInspector.svelte';

const { gql } = vi.hoisted(() => ({ gql: vi.fn() }));
vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$lib/api', async (orig) => ({ ...(await orig<typeof import('$lib/api')>()), gql: (...a: unknown[]) => gql(...a), onSignedOut: () => () => {} }));

const file = (scale: number) => ({ name: `${scale}x.webp`, format: 'WEBP', isStatic: false, scale, width: 32 * scale, height: 32 * scale, size: 1000 * scale });
const emote = (id: string, name: string, state = 'PENDING') =>
  ({
    id, name, state, visibility: 'PUBLIC', animated: false, tags: ['meme'], createdAt: '2026-11-21T10:00:00Z',
    flags: { zeroWidth: false, wide: false }, owner: { id: 'OWN', displayName: 'byteNod' },
    files: [1, 2, 3, 4].map(file),
  }) as unknown as EmoteFieldsFragment;

function answer() {
  gql.mockImplementation(async (_doc: unknown, vars: Record<string, unknown>) => {
    if ('accountId' in vars) return { accountEmotes: { total: 4, items: [emote('E1', 'pupHmm'), emote('E2', 'oldOne', 'APPROVED'), emote('E3', 'nope', 'REJECTED'), emote('E4', 'fine', 'APPROVED')] } };
    return { emoteHistory: [], emoteDuplicates: [], emoteNotes: [] };
  });
}

const both = { listing: true, personal: true };
const base = { place: 3, total: 41, busy: false, resolved: false, hasNext: true, onskip: () => {}, onact: () => {}, reviewer: both };

describe('ReviewInspector', () => {
  it('shows the upload at every size, its place and the uploader’s history', async () => {
    answer();
    render(ReviewInspector, { ...base, emote: emote('E1', 'pupHmm') });
    expect(screen.getByRole('heading', { name: 'pupHmm' })).toBeTruthy();
    expect(screen.getByText('3 / 41')).toBeTruthy();
    expect(screen.getAllByRole('figure')).toHaveLength(4);
    expect(screen.queryByText('NSFW')).toBeNull();
    // Earlier uploads leave this one out: two approved, one rejected.
    await screen.findByText('oldOne');
    expect(screen.getByText('approved').parentElement?.textContent).toContain('2');
    expect(screen.getByText('rejected').parentElement?.textContent).toContain('1');
  });

  it('sends the verdicts from its foot: Approve both first, then the single ones', async () => {
    answer();
    const onact = vi.fn();
    const onskip = vi.fn();
    render(ReviewInspector, { ...base, emote: emote('E1', 'pupHmm'), onact, onskip });
    await fireEvent.click(screen.getByRole('button', { name: 'Approve both' }));
    expect(onact).toHaveBeenLastCalledWith('both');
    await fireEvent.click(screen.getByRole('button', { name: 'Approve public listing' }));
    expect(onact).toHaveBeenLastCalledWith('listing');
    await fireEvent.click(screen.getByRole('button', { name: 'Approve personal use only' }));
    expect(onact).toHaveBeenLastCalledWith('personal');
    await fireEvent.click(screen.getByRole('button', { name: 'Deny public listing' }));
    expect(onact).toHaveBeenLastCalledWith('deny-listing');
    await fireEvent.click(screen.getByRole('button', { name: 'Deny personal use' }));
    expect(onact).toHaveBeenLastCalledWith('deny-personal');
    await fireEvent.click(screen.getByRole('button', { name: 'Reject' }));
    expect(onact).toHaveBeenLastCalledWith('reject');
    await fireEvent.click(screen.getByRole('button', { name: 'Skip to the next, no verdict' }));
    expect(onskip).toHaveBeenCalled();
    expect(screen.queryByRole('button', { name: /unlisted/i })).toBeNull();
  });

  it('disables the personal-use approval, with the reason, for an emote wider than 3:1', async () => {
    answer();
    const onact = vi.fn();
    const wide = { ...emote('E1', 'longBoi'), files: [1, 2, 3, 4].map((k) => ({ ...file(k), width: 128 * k, height: 32 * k })) } as unknown as EmoteFieldsFragment;
    render(ReviewInspector, { ...base, emote: wide, onact });
    const only = screen.getByRole('button', { name: /Approve personal use only/ }) as HTMLButtonElement;
    expect(only.disabled).toBe(true);
    expect(only.getAttribute('aria-label')).toContain('Personal emotes can’t be wider than 3:1.');
    expect(onact).not.toHaveBeenCalled();
    // The rest of the verdicts stay open, Approve both included (it decides the listing alone for it).
    expect((screen.getByRole('button', { name: 'Approve both' }) as HTMLButtonElement).disabled).toBe(false);
    expect((screen.getByRole('button', { name: 'Deny personal use' }) as HTMLButtonElement).disabled).toBe(false);
  });

  it('offers a reviewer with only the listing permission a plain Approve', () => {
    answer();
    render(ReviewInspector, { ...base, reviewer: { listing: true, personal: false }, emote: emote('E1', 'pupHmm') });
    expect(screen.getByRole('button', { name: 'Approve' })).toBeTruthy();
    expect(screen.queryByRole('button', { name: 'Approve both' })).toBeNull();
    expect(screen.queryByRole('button', { name: 'Deny personal use' })).toBeNull();
  });

  it('shows only approve and deny personal use in the personal queue', () => {
    answer();
    render(ReviewInspector, { ...base, mode: 'personal', emote: emote('E1', 'pupHmm', 'APPROVED') });
    expect(screen.getByRole('button', { name: 'Approve personal use' })).toBeTruthy();
    expect(screen.getByRole('button', { name: 'Deny personal use' })).toBeTruthy();
    expect(screen.queryByRole('button', { name: 'Reject' })).toBeNull();
    expect(screen.queryByRole('button', { name: 'Approve both' })).toBeNull();
    expect(screen.queryByRole('button', { name: 'Deny public listing' })).toBeNull();
  });

  it('shows both approvals on the facts', () => {
    answer();
    render(ReviewInspector, { ...base, emote: { ...emote('E1', 'pupHmm', 'APPROVED'), approvals: { publicListing: 'APPROVED', personalUse: 'DENIED' } } as EmoteFieldsFragment });
    expect(screen.getByText('Public listing').nextElementSibling?.textContent).toBe('Approved');
    expect(screen.getByText('Personal use').nextElementSibling?.textContent).toBe('Denied');
  });

  it('has no verdicts on resolved uploads', () => {
    answer();
    render(ReviewInspector, { ...base, resolved: true, emote: emote('E1', 'pupHmm', 'APPROVED') });
    expect(screen.queryByRole('button', { name: 'Approve' })).toBeNull();
  });
});
