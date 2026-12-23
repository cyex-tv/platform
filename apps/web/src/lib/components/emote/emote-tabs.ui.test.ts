// The emote page's tabs follow the address: `?tab=activity` opens Activity (a link or a reload),
// a click goes to the tab's address (the first tab's is clean) without scrolling, arrows replace
// the entry instead of adding one, and an unknown tab is tidied to the clean address.
import { cleanup, render, screen } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { ApiError } from '$lib/api';
import { session } from '$lib/tool/session.svelte';
import EmoteView from './EmoteView.svelte';
import type { PageEmote } from './emote-page';

const { gql, goto, here, invalidate } = vi.hoisted(() => ({ gql: vi.fn(), goto: vi.fn(), invalidate: vi.fn(), here: { url: new URL('http://x/emotes/E1') } }));
vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$lib/api', async (orig) => ({ ...(await orig<typeof import('$lib/api')>()), gql: (...a: unknown[]) => gql(...a), onSignedOut: () => () => {} }));
vi.mock('$app/navigation', () => ({ goto: (...a: unknown[]) => goto(...a), invalidateAll: (...a: unknown[]) => invalidate(...a), afterNavigate: vi.fn(), beforeNavigate: vi.fn() }));
vi.mock('$app/state', () => ({ page: here }));

const file = (scale: number, isStatic = false) => ({
  name: `${scale}x${isStatic ? '_static' : ''}.webp`, format: 'WEBP' as const, scale, width: 32 * scale, height: 32 * scale, size: 900, isStatic,
});
const emote = {
  id: 'E1', name: 'fernYawn', state: 'APPROVED', animated: false, tags: [], host: 'https://cdn.example/emotes/1',
  createdAt: '2026-11-17T10:00:00.000Z', channelCount: 2, visibility: 'PUBLIC',
  flags: { zeroWidth: false, private: false, wide: false },
  owner: { id: 'A1', displayName: 'nora_byte', avatar: null },
  files: [1, 2, 3, 4].flatMap((s) => [file(s), file(s, true)]),
} as unknown as PageEmote;
const channels = [{ platform: 'TWITCH' as const, login: 'c1', accountId: 'C1', displayName: 'chanOne', avatar: null }];
const view = () =>
  render(EmoteView, { emote, more: [], channels, channelCount: 1, back: { href: '/search', label: 'All emotes', back: false } });
const selected = () => screen.getAllByRole('tab').find((t) => t.getAttribute('aria-selected') === 'true')?.id;

beforeEach(() => {
  gql.mockReset();
  gql.mockImplementation(() => new Promise(() => {}));
  goto.mockReset();
});

describe('emote page tabs in the address', () => {
  it('opens the first tab on a clean address and asks for no change', () => {
    here.url = new URL('http://x/emotes/E1');
    view();
    expect(selected()).toBe('tab-channels');
    expect(goto).not.toHaveBeenCalled();
  });

  it('opens the tab the address names (a link or a reload)', () => {
    here.url = new URL('http://x/emotes/E1?tab=activity');
    view();
    expect(selected()).toBe('tab-activity');
    expect(screen.getByRole('tabpanel', { name: /Activity/ })).toBeTruthy();
    expect(goto).not.toHaveBeenCalled();
  });

  it('a click goes to the tab’s address, keeping scroll and focus; the first tab’s is clean', async () => {
    here.url = new URL('http://x/emotes/E1');
    const user = userEvent.setup();
    view();
    await user.click(screen.getByRole('tab', { name: /Activity/ }));
    expect(goto).toHaveBeenLastCalledWith('/emotes/E1?tab=activity', { noScroll: true, keepFocus: true, replaceState: false });
    goto.mockReset();
    here.url = new URL('http://x/emotes/E1?tab=activity');
    view();
    await user.click(screen.getAllByRole('tab', { name: /Channels/ }).at(-1)!);
    expect(goto).toHaveBeenLastCalledWith('/emotes/E1', { noScroll: true, keepFocus: true, replaceState: false });
  });

  it('arrow keys replace the entry instead of adding one per step', async () => {
    here.url = new URL('http://x/emotes/E1');
    const user = userEvent.setup();
    view();
    screen.getByRole('tab', { name: /Channels/ }).focus();
    await user.keyboard('{ArrowRight}');
    expect(goto).toHaveBeenLastCalledWith('/emotes/E1?tab=activity', { noScroll: true, keepFocus: true, replaceState: true });
  });

  it('falls back to the first tab for an unknown one and tidies the address', () => {
    here.url = new URL('http://x/emotes/E1?tab=nope');
    view();
    expect(selected()).toBe('tab-channels');
    expect(goto).toHaveBeenCalledWith('/emotes/E1', { noScroll: true, keepFocus: true, replaceState: true });
  });
});

// The Inspector layout (redesign, 2026/11/21): the preview column and the facts column.
describe('emote page layout', () => {
  it('shows one neutral stage with every size (the largest in focus) and a chat line', () => {
    here.url = new URL('http://x/emotes/E1');
    const { container } = view();
    const stage = container.querySelector('[data-testid="emote-stage"]')!;
    expect(stage.querySelector('.focus img')?.getAttribute('src')).toBe('https://cdn.example/emotes/1/4x.webp');
    expect(stage.querySelectorAll('img')).toHaveLength(4);
    expect(container.querySelector('.chatline img')?.getAttribute('alt')).toBe('fernYawn');
    // One line, edited in place: no second input row.
    expect(container.querySelector('.say, input[type="text"]')).toBeNull();
  });

  it('puts the name, the creator, the facts and the tabs in the right column', () => {
    here.url = new URL('http://x/emotes/E1');
    const { container } = view();
    const right = container.querySelector('.right')!;
    expect(right.querySelector('h1')?.textContent).toBe('fernYawn');
    expect(right.querySelector('a.creator')?.getAttribute('href')).toBe('/users/A1');
    const facts = [...right.querySelectorAll('.facts dt')].map((d) => d.textContent);
    expect(facts).toEqual(['Channels', 'Uploaded', 'Public listing', 'Personal use']);
    expect(right.querySelector('[role="tablist"]')).toBeTruthy();
    expect(screen.getByRole('navigation', { name: 'Breadcrumb' }).textContent).toMatch(/All emotes\s*\/\s*fernYawn/);
  });
});

// Owner request 2026/11/30: Channels first and the default, Activity always there, even for an
// emote no channel uses; a deleted emote (staff only) says so.
describe('emote page tabs: Channels and Activity', () => {
  it('opens on Channels with Activity next, even when no channel uses the emote', () => {
    here.url = new URL('http://x/emotes/E1');
    render(EmoteView, { emote: { ...emote, channelCount: 0 } as PageEmote, more: [], channels: [], channelCount: null, back: { href: '/search', label: 'All emotes', back: false } });
    expect(screen.getAllByRole('tab').map((t) => t.id)).toEqual(['tab-channels', 'tab-activity', 'tab-seasonal']);
    expect(selected()).toBe('tab-channels');
    expect(screen.getByText('No channels are using this emote yet.')).toBeTruthy();
  });

  it('lists each channel with the set holding the emote', () => {
    here.url = new URL('http://x/emotes/E1');
    const used = [{ ...channels[0], setId: 'S1', setName: 'Main set', alias: 'yawn', addedAt: '2026-11-20T10:00:00.000Z' }];
    render(EmoteView, { emote, more: [], channels: used, channelCount: 1, back: { href: '/search', label: 'All emotes', back: false } });
    const row = screen.getByTestId('emote-channels').textContent?.replace(/\s+/g, ' ') ?? '';
    expect(row).toMatch(/chanOne/);
    expect(row).toMatch(/in Main set as yawn/);
    expect(row).toMatch(/2026/);
  });

  it('lists someone on Twitch and Kick once, with a logo for each', () => {
    here.url = new URL('http://x/emotes/E1');
    const both = [{ ...channels[0], setId: 'S1', setName: 'Main set', also: [{ platform: 'KICK' as const, login: 'chanone_kick', setId: 'S1', setName: 'Main set' }] }];
    render(EmoteView, { emote, more: [], channels: both, channelCount: 2, back: { href: '/search', label: 'All emotes', back: false } });
    const list = screen.getByTestId('emote-channels');
    expect(list.querySelectorAll('li')).toHaveLength(1);
    expect([...list.querySelectorAll('a.platform')].map((a) => a.getAttribute('aria-label'))).toEqual([expect.stringMatching(/^Twitch: /), 'Kick: chanone_kick']);
    expect(list.querySelector('a[href="/channels/kick/chanone_kick"]')).toBeTruthy();
    // One set on both: said once.
    expect(list.textContent?.match(/Main set/g)).toHaveLength(1);
  });

  it('shows a deleted emote’s banner with when and by whom, and offers no changes', () => {
    here.url = new URL('http://x/emotes/E1');
    const gone = { ...emote, deleted: { at: '2026-11-25T08:30:00.000Z', by: { id: 'M1', displayName: 'modMia', avatar: null } } } as PageEmote;
    render(EmoteView, { emote: gone, more: [], channels: [], channelCount: null, back: { href: '/search', label: 'All emotes', back: false } });
    const banner = screen.getByTestId('emote-deleted');
    expect(banner.textContent).toMatch(/Deleted/);
    expect(banner.textContent).toMatch(/2026/);
    expect(banner.querySelector('a')?.getAttribute('href')).toBe('/users/M1');
    expect(screen.queryByRole('button', { name: /Add to set/i })).toBeNull();
  });
});

// Restore (owner answer 2026/11/30): staff with emotes.restore, within 7 days of the deletion.
describe('restoring a deleted emote', () => {
  const day = 86_400_000;
  const gone = (deletedDaysAgo: number) =>
    ({
      ...emote,
      deleted: {
        at: new Date(Date.now() - deletedDaysAgo * day).toISOString(),
        restorableUntil: new Date(Date.now() + (7 - deletedDaysAgo) * day).toISOString(),
        by: null,
      },
    }) as PageEmote;
  const show = (e: PageEmote) => render(EmoteView, { emote: e, more: [], channels: [], channelCount: null, back: { href: '/search', label: 'All emotes', back: false } });
  const as = (permissions: string[]) => {
    session.me = { id: 'S1', permissions, identities: [] } as unknown as typeof session.me;
  };
  afterEach(() => {
    session.me = null;
  });

  it('offers Restore within 7 days to holders, and restores', async () => {
    here.url = new URL('http://x/emotes/E1');
    as(['emotes.view_deleted', 'emotes.restore']);
    gql.mockImplementation(async (doc: unknown) => (JSON.stringify(doc).includes('restoreEmote') ? { restoreEmote: { id: 'E1', name: 'fernYawn' } } : new Promise(() => {})));
    show(gone(2));
    expect(screen.getByTestId('emote-deleted').textContent).toMatch(/can be restored until/);
    await userEvent.setup().click(screen.getByRole('button', { name: 'Restore emote' }));
    const call = gql.mock.calls.find((c) => JSON.stringify(c[0]).includes('restoreEmote'));
    expect(call?.[1]).toEqual({ id: 'E1' });
    await vi.waitFor(() => expect(invalidate).toHaveBeenCalled());
  });

  it('has no Restore after 7 days, nor without the permission', () => {
    here.url = new URL('http://x/emotes/E1');
    as(['emotes.view_deleted', 'emotes.restore']);
    show(gone(8));
    expect(screen.queryByRole('button', { name: 'Restore emote' })).toBeNull();
    cleanup();
    as(['emotes.view_deleted']);
    show(gone(1));
    expect(screen.queryByRole('button', { name: 'Restore emote' })).toBeNull();
  });

  it('says why when the API refuses', async () => {
    here.url = new URL('http://x/emotes/E1');
    as(['emotes.restore']);
    gql.mockImplementation(async (doc: unknown) => {
      if (JSON.stringify(doc).includes('restoreEmote')) throw new ApiError('This emote was deleted more than 7 days ago and can no longer be restored.', 'restore_window_passed');
      return new Promise(() => {});
    });
    show(gone(1));
    await userEvent.setup().click(screen.getByRole('button', { name: 'Restore emote' }));
    expect((await screen.findByRole('alert')).textContent).toMatch(/more than 7 days/);
  });
});
