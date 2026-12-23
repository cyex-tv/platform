// The removed pictures on an account's staff page (ADR 0054): the list, empty, failed, and lifting.
import { fireEvent, render, screen, waitFor } from '@testing-library/svelte';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import BlockedPictures from './BlockedPictures.svelte';

const { gql } = vi.hoisted(() => ({ gql: vi.fn() }));
vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$lib/api', async (orig) => ({ ...(await orig<typeof import('$lib/api')>()), gql: (...a: unknown[]) => gql(...a), onSignedOut: () => () => {} }));

const sha = 'ab12cd34ef56'.padEnd(64, '0');
const row = { sha256: sha, createdAt: '2026-12-03T10:00:00Z', createdBy: { id: 'S1', displayName: 'staffer' } };

beforeEach(() => gql.mockReset());

describe('removed pictures', () => {
  it('lists the start of each hash, the day and who', async () => {
    gql.mockResolvedValue({ blockedPictures: { items: [row], total: 1 } });
    render(BlockedPictures);
    const hash = await screen.findByText(sha.slice(0, 12));
    expect(hash.getAttribute('title')).toBe(sha);
    expect(screen.getByText('staffer')).toBeTruthy();
  });

  it('says plainly when there are none', async () => {
    gql.mockResolvedValue({ blockedPictures: { items: [], total: 0 } });
    render(BlockedPictures);
    expect(await screen.findByText(/No blocked pictures/)).toBeTruthy();
  });

  it('offers a retry when it can’t load', async () => {
    gql.mockRejectedValueOnce(new Error('down')).mockResolvedValue({ blockedPictures: { items: [], total: 0 } });
    render(BlockedPictures);
    await fireEvent.click(await screen.findByRole('button', { name: /retry|try again/i }));
    expect(await screen.findByText(/No blocked pictures/)).toBeTruthy();
  });

  it('lifts a block after a second click and reloads', async () => {
    let lifted = false;
    gql.mockImplementation(async (doc: unknown) => {
      if (String(doc).includes('liftPictureBlock')) {
        lifted = true;
        return { liftPictureBlock: true };
      }
      return { blockedPictures: lifted ? { items: [], total: 0 } : { items: [row], total: 1 } };
    });
    render(BlockedPictures);
    await fireEvent.click(await screen.findByRole('button', { name: /^Lift block/ }));
    await fireEvent.click(await screen.findByRole('button', { name: 'Lift', hidden: true }));
    await waitFor(() => expect(gql).toHaveBeenCalledWith(expect.anything(), { sha256: sha }));
    expect(await screen.findByText(/No blocked pictures/)).toBeTruthy();
  });

  it('lists and lifts removed offline screens the same way', async () => {
    gql.mockImplementation(async (doc: unknown) => (String(doc).includes('liftOfflineScreenBlock') ? { liftOfflineScreenBlock: true } : { blockedOfflineScreens: { items: [row], total: 1 } }));
    render(BlockedPictures, { kind: 'screens' });
    await fireEvent.click(await screen.findByRole('button', { name: /^Lift block/ }));
    await fireEvent.click(await screen.findByRole('button', { name: 'Lift', hidden: true }));
    await waitFor(() => expect(gql.mock.calls.some(([doc, v]) => String(doc).includes('liftOfflineScreenBlock') && v.sha256 === sha)).toBe(true));
  });
});
