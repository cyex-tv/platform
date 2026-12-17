// The pop-up announcements: newest first, one at a time, never over another dialog, closed with
// x, Escape or "Got it", and a close stays across reloads through the cookie (by ID and version).
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

const gql = vi.fn();
vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$lib/api', async (orig) => ({ ...(await orig<typeof import('$lib/api')>()), gql: (...a: unknown[]) => gql(...a), gqlPublic: (...a: unknown[]) => gql(...a), onSignedOut: () => () => {} }));

const pop = (id: string, title: string, over: object = {}) => ({
  id, kind: 'INFO', types: ['POPUP'], title, details: 'Longer text.\nSecond line.', text: 'Short line', linkUrl: '/shop', linkLabel: 'See them', badgeId: null,
  startsAt: null, endsAt: null, endedAt: null, createdAt: '2026-12-17T10:00:00.000Z', updatedAt: '2026-12-17T10:00:00.000Z', live: true, emote: null, ...over,
});
const dialog = () => document.querySelector<HTMLDialogElement>('dialog.popup-dlg');
const opened = () => waitFor(() => expect(dialog()?.open).toBe(true), { timeout: 4000 });

import AnnouncementPopup from './AnnouncementPopup.svelte';
import { popups } from './announcement.svelte';

// A fresh page load: the store forgets what the browser asked and read.
async function load() {
  popups.reset();
  render(AnnouncementPopup);
}

beforeEach(() => {
  gql.mockReset();
  localStorage.clear();
  document.cookie = 'cyexPopupClosed=; Path=/; Max-Age=0';
});
afterEach(() => cleanup());

describe('the pop-up announcement', () => {
  it('shows the newest first with its title, text and link button', async () => {
    gql.mockResolvedValue({ activePopups: [pop('P2', 'Winter event'), pop('P1', 'Older one')] });
    await load();
    await opened();
    expect(screen.getByRole('heading', { name: 'Winter event' })).toBeTruthy();
    expect(screen.getByText(/Longer text\./)).toBeTruthy();
    expect(screen.getByRole('link', { name: 'See them' }).getAttribute('href')).toBe('/shop');
    expect(dialog()!.getAttribute('aria-labelledby')).toBe('popup-title');
  });

  it('Got it closes it, remembers it in the cookie, and the next one follows', async () => {
    gql.mockResolvedValue({ activePopups: [pop('P2', 'Winter event'), pop('P1', 'Older one')] });
    await load();
    await opened();
    await fireEvent.click(screen.getByRole('button', { name: 'Got it' }));
    expect(document.cookie).toContain('cyexPopupClosed=P2~');
    await waitFor(() => expect(screen.getByRole('heading', { name: 'Older one' })).toBeTruthy(), { timeout: 4000 });
  });

  it('stays closed after a reload, and shows again when its text changes', async () => {
    gql.mockResolvedValue({ activePopups: [pop('P1', 'Only one')] });
    await load();
    await opened();
    await fireEvent.click(screen.getByRole('button', { name: 'Close' }));
    cleanup();
    await load();
    await new Promise((r) => setTimeout(r, 1500));
    expect(dialog()?.open ?? false).toBe(false);
    cleanup();
    gql.mockResolvedValue({ activePopups: [pop('P1', 'Only one', { text: 'Edited line' })] });
    await load();
    await opened();
  });

  it('waits while another dialog is open', async () => {
    const other = document.createElement('dialog');
    document.body.append(other);
    other.setAttribute('open', '');
    gql.mockResolvedValue({ activePopups: [pop('P1', 'Waits')] });
    await load();
    await new Promise((r) => setTimeout(r, 1500));
    expect(dialog()?.open ?? false).toBe(false);
    other.removeAttribute('open');
    await opened();
    other.remove();
  });
});
