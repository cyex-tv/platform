import { fireEvent, render, screen } from '@testing-library/svelte';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import type { EmoteFieldsFragment } from '$lib/gql/graphql';
import { forgetLooks } from '$lib/cosmetics/store.svelte';
import ReviewInspector from './ReviewInspector.svelte';

const { gql } = vi.hoisted(() => ({ gql: vi.fn() }));
vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$lib/api', async (orig) => ({ ...(await orig<typeof import('$lib/api')>()), gql: (...a: unknown[]) => gql(...a), onSignedOut: () => () => {} }));

const file = (scale: number) => ({ name: `${scale}x.webp`, format: 'WEBP', isStatic: false, scale, width: 32 * scale, height: 32 * scale, size: 1000 * scale });
const emote = (id: string, name: string, state = 'PENDING') =>
  ({
    id, name, state, visibility: 'PUBLIC', animated: false, tags: ['meme'], createdAt: '2026-11-21T10:00:00Z', host: 'https://cdn.example/e',
    flags: { zeroWidth: false, wide: false }, owner: { id: 'OWN', displayName: 'byteNod' },
    files: [1, 2, 3, 4].map(file),
  }) as unknown as EmoteFieldsFragment;

const SUNSET = { id: 'P1', name: 'Sunset', kind: 'LINEAR_GRADIENT', angle: 90, repeat: false, shape: 'CIRCLE', color: '#FF7A45',
  stops: [{ at: 0, color: '#FF7A45' }, { at: 1, color: '#8F5BFF' }], shadows: [], image: null };

function answer(paint: unknown = null) {
  gql.mockImplementation(async (doc: unknown, vars: Record<string, unknown>) => {
    if (String(doc).includes('accountCosmetics')) return { accountCosmetics: [{ accountId: 'OWN', badge: null, paint }] };
    if ('accountId' in vars) return { accountEmotes: { total: 4, items: [emote('E1', 'pupHmm'), emote('E2', 'oldOne', 'APPROVED'), emote('E3', 'nope', 'REJECTED'), emote('E4', 'fine', 'APPROVED')] } };
    return { emoteHistory: [], emoteDuplicates: [], emoteNotes: [] };
  });
}

const both = { listing: true, personal: true };
const base = { place: 3, total: 41, busy: false, resolved: false, hasNext: true, onnext: () => {}, onact: () => {}, reviewer: both };

beforeEach(() => {
  forgetLooks();
  gql.mockReset();
});

describe('ReviewInspector', () => {
  it('shows the upload at every size, its place and the uploader’s history', async () => {
    answer();
    render(ReviewInspector, { ...base, emote: emote('E1', 'pupHmm') });
    expect(screen.getByRole('heading', { name: 'pupHmm' })).toBeTruthy();
    expect(screen.getByText('3 / 41')).toBeTruthy();
    expect(screen.getAllByRole('figure')).toHaveLength(4);
    // Earlier uploads leave this one out: two approved, one denied.
    await screen.findByText('oldOne');
    expect(screen.getByText('approved').parentElement?.textContent).toContain('2');
    expect(screen.getByText('denied').parentElement?.textContent).toContain('1');
  });

  it('shows the chat line on a dark and a light ground, from the uploader in their paint', async () => {
    answer(SUNSET);
    const { container } = render(ReviewInspector, { ...base, emote: emote('E1', 'pupHmm') });
    const grounds = [...container.querySelectorAll<HTMLElement>('.ground')];
    expect(grounds.map((g) => g.dataset.theme)).toEqual(['dark', 'light']);
    for (const g of grounds) expect(g.querySelector('.chat')?.textContent).toContain('byteNod');
    // Never the made-up viewer the line used to show.
    expect(container.textContent).not.toContain('nora_byte');
    await vi.waitFor(() => expect(grounds[0].querySelector<HTMLElement>('.txt.painted')?.getAttribute('style') ?? '').toContain('linear-gradient'));
  });

  it('makes Approve the primary, Approve both quieter, and Deny listing the other', async () => {
    answer();
    const onact = vi.fn();
    const { container } = render(ReviewInspector, { ...base, emote: emote('E1', 'pupHmm'), onact });
    const approve = screen.getByRole('button', { name: 'Approve' });
    expect(approve.classList.contains('primary')).toBe(true);
    const bothBtn = screen.getByRole('button', { name: 'Approve both' });
    expect(bothBtn.classList.contains('primary')).toBe(false);
    await fireEvent.click(approve);
    expect(onact).toHaveBeenLastCalledWith('listing');
    await fireEvent.click(bothBtn);
    expect(onact).toHaveBeenLastCalledWith('both');
    await fireEvent.click(screen.getByRole('button', { name: 'Deny listing' }));
    expect(onact).toHaveBeenLastCalledWith('deny-listing');
    // No Delete without the permission for it.
    expect(screen.queryByRole('button', { name: 'Delete emote' })).toBeNull();
    // The rarer decisions wait behind More.
    expect(screen.getByRole('button', { name: 'More verdicts' })).toBeTruthy();
    expect(container.querySelector('.verdicts')?.textContent).not.toContain('Deny personal use');
  });

  it('has Delete beside it in both queues for who may delete', async () => {
    for (const mode of ['main', 'personal'] as const) {
      answer();
      const onact = vi.fn();
      const r = render(ReviewInspector, { ...base, mode, reviewer: { listing: true, personal: true, remove: true }, emote: emote('E1', 'pupHmm', mode === 'main' ? 'PENDING' : 'APPROVED'), onact });
      await fireEvent.click(screen.getByRole('button', { name: 'Delete emote' }));
      expect(onact).toHaveBeenLastCalledWith('delete');
      r.unmount();
    }
  });

  it('keeps Approve both open for an emote wider than 3:1, saying personal use will be denied', () => {
    answer();
    const wide = { ...emote('E1', 'longBoi'), files: [1, 2, 3, 4].map((k) => ({ ...file(k), width: 128 * k, height: 32 * k })) } as unknown as EmoteFieldsFragment;
    render(ReviewInspector, { ...base, emote: wide });
    expect((screen.getByRole('button', { name: 'Approve both' }) as HTMLButtonElement).disabled).toBe(false);
    expect(screen.getByRole('note').textContent).toContain('Personal use will be denied: too wide');
  });

  it('offers a reviewer with only the listing permission Approve and Deny listing', () => {
    answer();
    render(ReviewInspector, { ...base, reviewer: { listing: true, personal: false }, emote: emote('E1', 'pupHmm') });
    expect(screen.getByRole('button', { name: 'Approve' })).toBeTruthy();
    expect(screen.getByRole('button', { name: 'Deny listing' })).toBeTruthy();
    expect(screen.queryByRole('button', { name: 'Approve both' })).toBeNull();
  });

  it('shows only approve and deny personal use in the personal queue', () => {
    answer();
    render(ReviewInspector, { ...base, mode: 'personal', emote: emote('E1', 'pupHmm', 'APPROVED') });
    expect(screen.getByRole('button', { name: 'Approve personal use' })).toBeTruthy();
    expect(screen.getByRole('button', { name: 'Deny personal use' })).toBeTruthy();
    expect(screen.queryByRole('button', { name: 'Deny listing' })).toBeNull();
    expect(screen.queryByRole('button', { name: 'Approve both' })).toBeNull();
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
