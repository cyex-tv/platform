// Messages staff wrote to you: who is asked for, one call per close, and that their pop-ups come
// before every other one. Their text stays text.
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/svelte';
import { createRawSnippet } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

const { gql, where } = vi.hoisted(() => ({ gql: vi.fn(), where: { url: new URL('http://localhost/search'), data: {} as Record<string, unknown> } }));
vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$app/navigation', () => ({ goto: vi.fn(), beforeNavigate: vi.fn(), afterNavigate: vi.fn() }));
vi.mock('$app/state', () => ({ page: { get url() { return where.url; }, get data() { return where.data; } }, navigating: { to: null } }));
vi.mock('$lib/api', async (orig) => ({ ...(await orig<typeof import('$lib/api')>()), gql: (...a: unknown[]) => gql(...a), gqlPublic: (...a: unknown[]) => gql(...a), onSignedOut: () => () => {} }));
vi.mock('$lib/tool/session.svelte', async (orig) => ({ ...(await orig<typeof import('$lib/tool/session.svelte')>()), loadMe: () => new Promise(() => {}) }));

import Layout from '../../routes/+layout.svelte';
import { session } from '$lib/tool/session.svelte';
import { CLOSE_STAFF_MESSAGE, MY_STAFF_MESSAGES } from '$lib/queries/staff-messages';
import { ACTIVE_ANNOUNCEMENT, ACTIVE_POPUPS, UNREAD_COUNT } from '$lib/queries';
import { banner, popups } from './announcement.svelte';
import { AWAY_MS, staffMessages } from './staff-messages.svelte';

const msg = (id: string, over: object = {}) => ({ id, tone: 'INFO', title: `Title ${id}`, text: 'Hello.', senderName: null, open: ['POPUP'], createdAt: '2026-12-30T10:00:00.000Z', ...over });
const announcement = (title: string) => ({
  id: 'ANN1', kind: 'INFO', types: ['POPUP'], title, details: null, text: 'Site news line', linkUrl: null, linkLabel: null, badgeId: null,
  startsAt: null, endsAt: null, endedAt: null, createdAt: '2026-12-17T10:00:00.000Z', updatedAt: '2026-12-17T10:00:00.000Z', live: true, emote: null,
});

let mine: unknown[] = [];
let popupList: unknown[] = [];
let closeFails = false;
const asked = (doc: unknown) => gql.mock.calls.filter((c) => c[0] === doc);
const closes = () => asked(CLOSE_STAFF_MESSAGE).map((c) => `${c[1].id}:${c[1].place}`);
const dialog = () => document.querySelector<HTMLDialogElement>('dialog.staff-dlg');
const opened = (title: string) =>
  waitFor(() => {
    expect(dialog()?.open).toBe(true);
    expect(dialog()!.querySelector('h2')!.textContent).toBe(title);
  }, { timeout: 4000 });
const wait = (ms: number) => new Promise((r) => setTimeout(r, ms));
const children = createRawSnippet(() => ({ render: () => '<p>page</p>' }));
const signIn = (id: string) => {
  session.me = { id, identities: [], permissions: [], roles: [], importPromptSeen: true } as unknown as typeof session.me;
  session.known = true;
};
const got = () => fireEvent.click(screen.getByRole('button', { name: 'Got it' }));

beforeEach(() => {
  mine = [];
  popupList = [];
  closeFails = false;
  where.url = new URL('http://localhost/search');
  where.data = {};
  popups.reset();
  banner.current = undefined;
  banner.closed = undefined;
  staffMessages.forget();
  localStorage.clear();
  document.cookie = 'cyexPopupClosed=; Path=/; Max-Age=0';
  gql.mockReset();
  gql.mockImplementation((doc: unknown) => {
    if (doc === MY_STAFF_MESSAGES) return Promise.resolve({ myStaffMessages: mine });
    if (doc === CLOSE_STAFF_MESSAGE) return closeFails ? Promise.reject(new Error('down')) : Promise.resolve({ closeStaffMessage: true });
    if (doc === ACTIVE_POPUPS) return Promise.resolve({ activePopups: popupList });
    if (doc === ACTIVE_ANNOUNCEMENT) return Promise.resolve({ activeAnnouncement: null });
    if (doc === UNREAD_COUNT) return Promise.resolve({ unreadNotificationCount: 0 });
    return new Promise(() => {});
  });
  session.me = null;
  session.known = false;
  session.ended = false;
});
afterEach(cleanup);

describe('staff messages', () => {
  it('asks nothing for a signed-out visitor', async () => {
    session.known = true;
    render(Layout, { children });
    await wait(400);
    expect(asked(MY_STAFF_MESSAGES)).toHaveLength(0);
  });

  it('shows two pop-ups one after the other, oldest first, before the announcement, each closed once', async () => {
    mine = [msg('NEW', { createdAt: '2026-12-31T10:00:00.000Z' }), msg('OLD', { tone: 'WARNING', senderName: 'nora_byte', open: ['BANNER', 'POPUP'] })];
    popupList = [announcement('Site news')];
    signIn('A');
    render(Layout, { children });
    await opened('Title OLD');
    expect(dialog()!.textContent).toContain('From nora_byte');
    expect(dialog()!.textContent).toContain('2026/12/30');
    expect(dialog()!.classList.contains('warning')).toBe(true);
    expect(asked(ACTIVE_POPUPS)).toHaveLength(0);
    const button = screen.getByRole('button', { name: 'Got it' });
    await fireEvent.click(button);
    await fireEvent.click(button);
    expect(closes().sort()).toEqual(['OLD:BANNER', 'OLD:POPUP']);
    await opened('Title NEW');
    expect(dialog()!.textContent).toContain('From cyex.tv');
    await got();
    expect(closes()).toHaveLength(3);
    await waitFor(() => expect(asked(UNREAD_COUNT).length).toBeGreaterThan(0));
    await waitFor(() => expect(document.querySelector('dialog.popup-dlg[open]')).toBeTruthy(), { timeout: 4000 });
  }, 15_000);

  it('a failed close does not bring it back or call again in this visit', async () => {
    closeFails = true;
    mine = [msg('A1')];
    signIn('A');
    render(Layout, { children });
    await opened('Title A1');
    await got();
    await staffMessages.load();
    await wait(700);
    expect(dialog()!.open).toBe(false);
    expect(closes()).toEqual(['A1:POPUP']);
  });

  it('another account, or signing out, takes the other person’s messages away without closing them', async () => {
    mine = [msg('A1', { open: ['BANNER', 'POPUP'] })];
    signIn('A');
    render(Layout, { children });
    await opened('Title A1');
    mine = [];
    signIn('B');
    await waitFor(() => expect(dialog()!.open).toBe(false));
    await waitFor(() => expect(asked(MY_STAFF_MESSAGES)).toHaveLength(2), { timeout: 3000 });
    expect(staffMessages.banner).toBeNull();
    session.me = null;
    await wait(50);
    expect(staffMessages.account).toBeNull();
    expect(closes()).toEqual([]);
  });

  it('asks again only when the tab was away ten minutes', async () => {
    signIn('A');
    render(Layout, { children });
    await waitFor(() => expect(asked(MY_STAFF_MESSAGES)).toHaveLength(1), { timeout: 3000 });
    const now = vi.spyOn(Date, 'now').mockReturnValue(1_000_000);
    const state = vi.spyOn(document, 'visibilityState', 'get');
    const turn = (v: 'hidden' | 'visible', at: number) => {
      state.mockReturnValue(v);
      now.mockReturnValue(at);
      document.dispatchEvent(new Event('visibilitychange'));
    };
    turn('hidden', 1_000_000);
    turn('visible', 1_000_000 + AWAY_MS - 1);
    expect(asked(MY_STAFF_MESSAGES)).toHaveLength(1);
    turn('hidden', 2_000_000);
    turn('visible', 2_000_000 + AWAY_MS);
    expect(asked(MY_STAFF_MESSAGES)).toHaveLength(2);
    vi.restoreAllMocks();
  });

  it('waits while signing in or returning from a checkout', async () => {
    where.url = new URL('http://localhost/shop?checkout=1');
    mine = [msg('A1')];
    signIn('A');
    render(Layout, { children });
    await waitFor(() => expect(staffMessages.settled).toBe(true), { timeout: 3000 });
    await wait(300);
    expect(dialog()?.open ?? false).toBe(false);
  });

  it('the banner stands in the announcement’s place, Read opens it all, and × closes only the banner', async () => {
    where.data = { announcement: announcement('x'), announceClosed: [] };
    const long = `<script>alert(1)</script>\n\u202Egnp.exe ${'w'.repeat(80)}\n${'a'.repeat(1000)}`;
    mine = [msg('B2', { open: ['BANNER'], title: '<img src=x onerror=alert(1)>', text: long }), msg('B1', { open: ['BANNER'] })];
    signIn('A');
    render(Layout, { children });
    await waitFor(() => expect(document.querySelector('aside.staffbar')).toBeTruthy(), { timeout: 3000 });
    expect(document.querySelector('aside.announce')).toBeNull();
    expect(document.querySelector('aside.staffbar img')).toBeNull();
    await fireEvent.click(screen.getByRole('button', { name: 'Read' }));
    await opened('<img src=x onerror=alert(1)>');
    const body = dialog()!.querySelector('#staff-msg-text')!;
    expect(body.textContent).toBe(long);
    expect(dialog()!.querySelector('script, img')).toBeNull();
    expect(closes()).toEqual([]);
    await got();
    expect(closes()).toEqual(['B2:BANNER']);
    await waitFor(() => expect(document.querySelector('aside.staffbar')!.textContent).toContain('Title B1'));
    await fireEvent.click(screen.getByRole('button', { name: 'Dismiss message' }));
    expect(closes()).toEqual(['B2:BANNER', 'B1:BANNER']);
    await waitFor(() => expect(document.querySelector('aside.announce')).toBeTruthy());
  });
});
