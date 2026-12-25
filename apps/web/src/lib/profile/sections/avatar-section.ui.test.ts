// Your profile → Profile picture (ADR 0051): the empty state says what to do, a picture is picked
// again with one click, and the tab says why when you can't upload (not a subscriber, stopped by
// staff until a day or for good).
import { fireEvent, render, screen, waitFor } from '@testing-library/svelte';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { avatars } from '../avatars.svelte';
import AvatarSection from './AvatarSection.svelte';

const { gql } = vi.hoisted(() => ({ gql: vi.fn() }));
vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$lib/api', async (orig) => ({ ...(await orig<typeof import('$lib/api')>()), gql: (...a: unknown[]) => gql(...a), onSignedOut: () => () => {} }));
vi.mock('$lib/tool/session.svelte', async (orig) => ({
  ...(await orig<typeof import('$lib/tool/session.svelte')>()),
  loadMe: async () => {},
}));

const LIMITS = { maxBytes: 8 * 1024 * 1024, maxSide: 2048, maxFrames: 250, maxDurationMs: 15000, history: 5, uploadsPerHour: 10 };
const files = (n: number, animated: boolean) => ({
  animated,
  animatedPreferred: true,
  staticUrl: `https://cdn.test/avatars/${String(n).repeat(64).slice(0, 64)}/4x${animated ? '_static' : ''}.webp`,
  animatedUrl: animated ? `https://cdn.test/avatars/${String(n).repeat(64).slice(0, 64)}/4x.webp` : null,
  sizes: [],
});
const pic = (n: number, animated = false) => ({
  id: `P${n}`, state: 'READY', error: null, animated, width: 512, height: 512, createdAt: `2026-11-2${n}T10:00:00Z`, files: files(n, animated),
});
const mine = (over: Record<string, unknown> = {}) => ({
  subscribed: true, currentId: 'P1', animated: true, pictures: [pic(1, true), pic(2), pic(3), pic(4), pic(5)],
  fallbackPlatform: 'TWITCH', fallbackAvatar: 'https://twitch.test/me.png', blocked: null, limits: LIMITS, ...over,
});

beforeEach(() => {
  gql.mockReset();
  avatars.mine = null;
  avatars.loading = false;
  avatars.upload = null;
  avatars.busy = null;
  avatars.shown = undefined;
});

describe('the Profile picture tab', () => {
  it('tells a subscriber with no pictures what to do next', async () => {
    gql.mockResolvedValue({ myAvatars: mine({ currentId: null, pictures: [] }) });
    render(AvatarSection);
    expect(await screen.findByTestId('avatar-empty')).toBeTruthy();
    expect(screen.getByText(/No pictures yet\. Upload one/)).toBeTruthy();
    expect(screen.getAllByRole('button', { name: /Upload picture/ }).length).toBeGreaterThan(0);
    expect(screen.getByText(/Your Twitch picture/)).toBeTruthy();
    expect(screen.getByText(/GIF, PNG, APNG, JPEG, WebP or AVIF, up to 8 MB and 2048 px a side/)).toBeTruthy();
  });

  it('shows both versions of an animated picture and switches back with one click', async () => {
    gql.mockImplementation(async (doc: unknown, v: { id?: string | null }) => {
      if (String(doc).includes('setAvatar(')) return { setAvatar: mine({ currentId: v.id ?? null }) };
      return { myAvatars: mine() };
    });
    render(AvatarSection);
    expect(await screen.findByText('Still, for reduced motion')).toBeTruthy();
    expect(screen.queryByText('5/5')).toBeNull(); // no count beside the title: the last 5 are simply kept
    const inUse = screen.getByRole('button', { name: /in use/ });
    expect(inUse.getAttribute('aria-pressed')).toBe('true');
    await fireEvent.click(screen.getByRole('button', { name: 'Use picture from 2026/11/23' }));
    await waitFor(() => expect(gql).toHaveBeenCalledWith(expect.anything(), { id: 'P3' }));
    await waitFor(() => expect(screen.getByRole('button', { name: /2026\/11\/23, in use/ })).toBeTruthy());
  });

  it('switches to the connection picture without deleting anything', async () => {
    gql.mockImplementation(async (doc: unknown, v: { id?: string | null }) => {
      if (String(doc).includes('setAvatar(')) return { setAvatar: mine({ currentId: v.id ?? null }) };
      return { myAvatars: mine() };
    });
    render(AvatarSection);
    const sw = (await screen.findByRole('switch', { name: 'Use my Twitch picture' })) as HTMLInputElement;
    expect(sw.checked).toBe(false);
    await fireEvent.click(sw);
    await waitFor(() => expect(gql).toHaveBeenCalledWith(expect.anything(), { id: null }));
    await waitFor(() => expect(sw.checked).toBe(true));
  });

  it('says custom pictures are for subscribers, links to subscribe, and greys the history', async () => {
    gql.mockResolvedValue({ myAvatars: mine({ subscribed: false }) });
    render(AvatarSection);
    const note = await screen.findByTestId('avatar-subscribe');
    expect(note.textContent).toMatch(/Custom profile pictures are for subscribers/);
    expect(screen.getByRole('link', { name: 'Subscribe' }).getAttribute('href')).toBe('/me/subscription');
    expect(screen.queryByRole('button', { name: /Upload picture/ })).toBeNull();
    for (const b of screen.getAllByRole('button', { name: /^(Use picture|Picture) from/ })) expect((b as HTMLButtonElement).disabled).toBe(true);
    // Nothing to switch while the connection's picture shows anyway.
    expect(screen.queryByRole('switch', { name: 'Use my Twitch picture' })).toBeNull();
    expect(screen.getByText('Kept for when you subscribe again.')).toBeTruthy();
  });

  it('says until when staff stopped uploads, or that it is for good', async () => {
    gql.mockResolvedValue({ myAvatars: mine({ blocked: { until: '2026-12-24T12:00:00Z' } }) });
    const first = render(AvatarSection);
    expect((await screen.findByTestId('avatar-blocked')).textContent).toMatch("You can't upload profile pictures until 2026/12/24.");
    expect(screen.queryByRole('button', { name: /Upload picture/ })).toBeNull();
    // Switching between the pictures you have still works.
    expect((screen.getByRole('button', { name: 'Use picture from 2026/11/22' }) as HTMLButtonElement).disabled).toBe(false);
    first.unmount();
    avatars.mine = null;
    gql.mockResolvedValue({ myAvatars: mine({ blocked: { until: null } }) });
    render(AvatarSection);
    expect((await screen.findByTestId('avatar-blocked')).textContent).toMatch("You can't upload profile pictures anymore.");
  });

  it('labels a failed picture short, with the reason on the label', async () => {
    gql.mockResolvedValue({ myAvatars: mine({ pictures: [pic(1), { ...pic(2), state: 'FAILED', error: 'The file is damaged.' }] }) });
    render(AvatarSection);
    const label = await screen.findByText('Failed');
    expect(label.getAttribute('title')).toBe('The file is damaged.');
    expect(screen.queryByText("Couldn't process")).toBeNull();
  });
});
