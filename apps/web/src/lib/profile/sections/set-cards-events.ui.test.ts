// Earned event sets on the Emote sets tab (ADR 0044): after the personal card, yellow, sparkles, linking to the event page.
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { forgetProfile } from '../data.svelte';
import { session } from '$lib/tool/session.svelte';
import SetCards from './SetCards.svelte';

const { gql } = vi.hoisted(() => ({ gql: vi.fn() }));
vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$lib/api', async (orig) => ({ ...(await orig<typeof import('$lib/api')>()), gql: (...a: unknown[]) => gql(...a), onSignedOut: () => () => {} }));
vi.mock('$app/state', () => ({ page: { url: new URL('http://x/users/U1'), state: {} } }));
vi.mock('$app/navigation', () => ({ goto: vi.fn(), invalidateAll: vi.fn(), afterNavigate: vi.fn(), beforeNavigate: vi.fn() }));

const card = (id: string, name: string, kind: string) => ({ id, name, kind, capacity: 10, slotsUsed: 0, active: false, preview: [] });

beforeEach(() => {
  forgetProfile();
  gql.mockReset();
  gql.mockImplementation(async (doc: unknown) => {
    const q = String(doc);
    if (q.includes('accountEventSets'))
      return { accountEventSets: [{ event: { id: 'EV1', slug: 'winter', title: 'Winter Games', state: 'LIVE' }, set: { id: 'ES1', name: 'Winter set', kind: 'EVENT', capacity: 20, slotsUsed: 0, emotes: [] }, source: 'CLAIM', earnedAt: '2026-11-20T00:00:00Z' }] };
    if (q.includes('accountSets')) return { accountSets: [card('S1', 'Main', 'CHANNEL'), card('S2', 'Mine', 'PERSONAL'), card('S3', 'Late', 'CHANNEL')] };
    return {};
  });
});
afterEach(() => {
  cleanup();
  session.me = null;
});

describe('your set cards', () => {
  it('come without emotes; each card on the page asks for its first ten, once', async () => {
    const sets = Array.from({ length: 30 }, (_, i) => ({ id: `S${i}`, name: `Set ${i}`, kind: 'CHANNEL', isDefault: false, visibility: 'LISTED', capacity: 1000, slotsUsed: i === 1 ? 0 : 1000, owner: { id: 'U1', displayName: 'quietoak', avatar: null } }));
    const asked: unknown[] = [];
    gql.mockImplementation(async (doc: unknown, vars: { id: string }) => {
      const q = String(doc);
      if (q.includes('query ProfileMine')) return { myChannels: [], mySets: sets };
      if (q.includes('accountEventSets')) return { accountEventSets: [] };
      if (q.includes('query SetEmotes')) {
        asked.push(vars);
        return { setEmotes: { total: 1000, items: [{ name: 'a', zeroWidth: false, addedAt: '', emote: { id: 'E1', host: `https://cdn.example/${vars.id}`, animated: false, files: [{ name: '1x.webp', width: 32, height: 32, isStatic: false }] } }] } };
      }
      return {};
    });
    render(SetCards, { accountId: 'U1', mine: true, canCreate: false });
    expect((await screen.findByText('Set 0')).closest('a')!.textContent).toContain('1.000');
    await waitFor(() => expect(document.querySelector('[data-set-card="S0"] img')?.getAttribute('src')).toContain('https://cdn.example/S0/'));
    // The 24 cards shown, but for the empty one.
    expect(asked).toHaveLength(23);
    expect(asked[0]).toEqual({ id: 'S0', page: 1, perPage: 10 });
    await fireEvent.click(screen.getByRole('button', { name: 'Show 6 more' }));
    await waitFor(() => expect(asked).toHaveLength(29));
  });
});

describe('event set cards', () => {
  it('shows an earned event set after the personal card, yellow, with sparkles, opening the event page', async () => {
    render(SetCards, { accountId: 'U1', mine: false, canCreate: false });
    const link = (await screen.findByText('Winter set')).closest('a')!;
    expect(link.getAttribute('href')).toBe('/events/winter');
    expect(link.classList.contains('event')).toBe(true);
    expect(link.textContent).toContain('Event');
    expect(link.querySelector('svg')).toBeTruthy();
    expect(screen.getByTitle('Event set: earned in Winter Games')).toBeTruthy();
    const names = [...document.querySelectorAll('.cards .nm')].map((n) => n.textContent);
    expect(names).toEqual(['Main', 'Mine', 'Winter set', 'Late']);
    expect(screen.queryByRole('button', { name: 'Set actions for Winter set' })).toBeNull();
  });

  it('says when the event sets couldn’t be read, and shows them after Try again', async () => {
    const base = gql.getMockImplementation()!;
    let down = true;
    gql.mockImplementation(async (doc: unknown) => {
      if (down && String(doc).includes('accountEventSets')) throw new Error('Too many requests.');
      if (String(doc).includes('accountSets')) return { accountSets: [] };
      return base(doc);
    });
    render(SetCards, { accountId: 'U1', mine: false, canCreate: false, name: 'nora' });
    expect(await screen.findByText(/Couldn’t load the event sets/)).toBeTruthy();
    expect(screen.queryByText('No sets yet')).toBeNull();
    down = false;
    await fireEvent.click(screen.getByRole('button', { name: 'Try again' }));
    expect(await screen.findByText('Winter set')).toBeTruthy();
    expect(screen.queryByText(/Couldn’t load the event sets/)).toBeNull();
  });
});

describe('making a set', () => {
  const as = (permissions: string[]) => (session.me = { id: 'U1', permissions } as unknown as typeof session.me);
  const open = async (props: { mine: boolean; canCreate: boolean }) => {
    render(SetCards, { accountId: 'U1', ...props });
    await fireEvent.click((await screen.findAllByRole('button', { name: 'New set' }))[0]);
  };
  beforeEach(() => {
    // jsdom has no modal dialogs.
    HTMLDialogElement.prototype.showModal ??= function (this: HTMLDialogElement) { this.open = true; };
    HTMLDialogElement.prototype.close ??= function (this: HTMLDialogElement) { this.open = false; };
  });

  it('has no type to pick and no word of personal sets for normal users', async () => {
    as(['emotes.upload']);
    gql.mockImplementation(async (doc: unknown) => (String(doc).includes('query ProfileMine') ? { myChannels: [], mySets: [] } : { accountEventSets: [] }));
    await open({ mine: true, canCreate: true });
    const dialog = document.querySelector('dialog')!;
    expect(dialog.textContent).toContain('For a channel’s chat.');
    expect(dialog.textContent).not.toMatch(/personal/i);
    expect(screen.queryByRole('radio', { name: /Personal/, hidden: true })).toBeNull();
  });

  it('lets staff pick Personal on their own account', async () => {
    as(['sets.personal']);
    gql.mockImplementation(async (doc: unknown) => (String(doc).includes('query ProfileMine') ? { myChannels: [], mySets: [] } : { accountEventSets: [] }));
    await open({ mine: true, canCreate: true });
    expect(document.querySelector('dialog')!.textContent).toMatch(/Channel.*Personal/s);
  });

  it('gives staff only a personal set to make on someone else’s profile, and others no button', async () => {
    as(['sets.edit_any']);
    await open({ mine: false, canCreate: false });
    const dialog = document.querySelector('dialog')!;
    expect(dialog.textContent).toContain('An extra personal set.');
    expect(dialog.textContent).not.toContain('For a channel’s chat.');
    cleanup();
    as(['emotes.review']);
    render(SetCards, { accountId: 'U1', mine: false, canCreate: false });
    await screen.findByText('Winter set');
    expect(screen.queryByRole('button', { name: 'New set' })).toBeNull();
  });
});
