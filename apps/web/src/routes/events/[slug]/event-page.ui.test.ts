// The event page (ADR 0044): the claim block for each viewer, and the plain messages for the claim's errors.
import { cleanup, render, screen, waitFor } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { again } from '$lib/tool/same-account';
import { session } from '$lib/tool/session.svelte';
import Page from './+page.svelte';

const { gql, who } = vi.hoisted(() => ({ gql: vi.fn(), who: { id: 'ME' } }));
vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$lib/api', async (orig) => ({ ...(await orig<typeof import('$lib/api')>()), gql: (...a: unknown[]) => (String(a[0]).includes('query Me {') ? Promise.resolve({ me: { id: who.id } }) : gql(...a)), onSignedOut: () => () => {} }));
vi.mock('$app/state', () => ({ page: { url: new URL('http://x/events/winter'), state: {} } }));
vi.mock('$app/navigation', () => ({ goto: vi.fn(), invalidateAll: vi.fn(), afterNavigate: vi.fn(), replaceState: vi.fn() }));

const OWNER = { id: 'OWN', displayName: 'quietoak', avatar: null };
const pic = (id: string, name: string) => ({ id, name, host: `https://cdn.example/${id}`, animated: false, files: [{ name: '1x.webp', width: 32, height: 32, isStatic: false }], owner: OWNER, flags: 0, state: 'APPROVED' });
const EVENT = {
  id: 'EV1', slug: 'winter', title: 'Winter Games', description: 'Cheer along.', banner: null, state: 'LIVE', claimFrom: '2026-11-15T00:00:00Z', claimUntil: null,
  claimRoleName: null, claimOpen: true, holderCount: 1204, held: null, badges: [], paints: [], giftGoals: [],
  set: { id: 'S1', name: 'Winter set', capacity: 20, emotes: [{ name: 'Pog', zeroWidth: false, addedAt: '2026-11-01T00:00:00Z', emote: pic('E1', 'Pog') }] },
};
type PageData = import('./$types').PageData;
const show = (event: Record<string, unknown>) => render(Page, { data: { slug: 'winter', event: { ...EVENT, ...event }, meta: {} } as unknown as PageData });
const ME = { id: 'ME', displayName: 'me', avatar: null, permissions: [], roles: [] } as never;
const isMutation = (doc: unknown) => String(doc).includes('mutation ClaimEvent');

beforeEach(() => {
  gql.mockReset();
  gql.mockImplementation(async () => ({ event: { ...EVENT, held: false } }));
  session.known = true;
  who.id = 'ME';
});
afterEach(() => {
  cleanup();
  session.me = null;
});

describe('event page', () => {
  it('shows the title and the holder count', () => {
    show({});
    expect(screen.getByRole('heading', { name: 'Winter Games' })).toBeTruthy();
    expect(screen.getByText(/people have/).parentElement?.textContent).toContain('1.204');
  });

  it('signed out: a sign-in link when the claim is open, nothing to press when it is closed', () => {
    show({});
    expect(screen.getByRole('link', { name: /Sign in to claim/ })).toBeTruthy();
    cleanup();
    show({ claimOpen: false });
    expect(screen.queryByRole('link', { name: /Sign in to claim/ })).toBeNull();
    expect(screen.getByText('The claim is closed.')).toBeTruthy();
  });

  it('signed in with the claim open: Claim, then "You have this"', async () => {
    session.me = ME;
    gql.mockImplementation(async (doc: unknown) => (isMutation(doc) ? { claimEvent: { id: 'EV1', held: true, holderCount: 1205, claimOpen: true } } : { event: { ...EVENT, held: false } }));
    show({});
    const button = await screen.findByRole('button', { name: 'Claim' });
    await waitFor(() => expect((button as HTMLButtonElement).disabled).toBe(false));
    await userEvent.setup().click(button);
    expect(await screen.findByText('You have this')).toBeTruthy();
    expect(screen.queryByRole('button', { name: 'Claim' })).toBeNull();
  });

  it('claims nothing once another account signed in: the page loads again', async () => {
    session.me = ME;
    who.id = 'OTHER';
    const load = vi.spyOn(again, 'load').mockImplementation(() => {});
    show({});
    const button = await screen.findByRole('button', { name: 'Claim' });
    await waitFor(() => expect((button as HTMLButtonElement).disabled).toBe(false));
    await userEvent.setup().click(button);
    await waitFor(() => expect(load).toHaveBeenCalledTimes(1));
    expect(gql.mock.calls.filter(([doc]) => isMutation(doc))).toEqual([]);
    load.mockRestore();
  });

  it('a holder sees "You have this" and no Claim', async () => {
    session.me = ME;
    gql.mockImplementation(async () => ({ event: { ...EVENT, held: true } }));
    show({});
    expect(await screen.findByText('You have this')).toBeTruthy();
    expect(screen.queryByRole('button', { name: 'Claim' })).toBeNull();
  });

  it('a closed claim for a signed-in viewer has no Claim button', async () => {
    session.me = ME;
    gql.mockImplementation(async () => ({ event: { ...EVENT, claimOpen: false, held: false } }));
    show({ claimOpen: false });
    expect(await screen.findByText('The claim is closed.')).toBeTruthy();
    expect(screen.queryByRole('button', { name: 'Claim' })).toBeNull();
  });

  it('says why a claim failed, by error code', async () => {
    const { ApiError } = await import('$lib/api');
    session.me = ME;
    gql.mockImplementation(async (doc: unknown) => {
      if (isMutation(doc)) throw new ApiError('x', 'claim_role_required');
      return { event: { ...EVENT, held: false } };
    });
    show({});
    const button = await screen.findByRole('button', { name: 'Claim' });
    await waitFor(() => expect((button as HTMLButtonElement).disabled).toBe(false));
    await userEvent.setup().click(button);
    expect((await screen.findByRole('alert')).textContent).toContain('required role');
  });

  describe('gift goals', () => {
    const GOALS = [
      { giftsNeeded: 3, countsFrom: '2026-11-25T00:00:00Z', countsUntil: '2026-12-20T00:00:00Z', cosmetics: [{ kind: 'PAINT', id: 'P1', name: 'Aurora', badge: null, paint: { id: 'P1', name: 'Aurora', kind: 'LINEAR_GRADIENT', angle: 90, repeat: false, shape: 'CIRCLE', color: null, stops: [{ at: 0, color: '#ff0000' }, { at: 1, color: '#0000ff' }], shadows: [], image: null, tooltip: '' } }] },
      { giftsNeeded: 10, countsFrom: '2026-11-25T00:00:00Z', countsUntil: '2026-12-20T00:00:00Z', cosmetics: [] },
    ];

    it('lists what each goal unlocks, with a sign-in hint and no progress for a signed-out viewer', () => {
      show({ giftGoals: GOALS });
      const box = screen.getByTestId('gift-goals');
      expect(box.textContent).toContain('3 gifts');
      expect(box.textContent).toContain('10 gifts');
      expect(box.textContent).toContain('Aurora');
      expect(box.textContent).toContain('A one-year gift counts as 12');
      expect(screen.getByRole('link', { name: 'Sign in' })).toBeTruthy();
      expect(screen.queryByText(/of 10 gifted/)).toBeNull();
    });

    it('signed in: your own progress, and a goal you reached', async () => {
      session.me = ME;
      gql.mockImplementation(async (doc: unknown) =>
        String(doc).includes('query MyEventGiftProgress')
          ? { myEventGiftProgress: { gifts: 7, goals: [{ goalId: 'G1', giftsNeeded: 3, gifts: 7, reached: true }, { goalId: 'G2', giftsNeeded: 10, gifts: 7, reached: false }] } }
          : { event: { ...EVENT, held: false, giftGoals: GOALS } },
      );
      show({ giftGoals: GOALS });
      expect(await screen.findByText('7 of 10 gifted')).toBeTruthy();
      expect(screen.getByText('Unlocked')).toBeTruthy();
      expect(screen.getByRole('meter', { name: '7 of 10 gifted' })).toBeTruthy();
    });

    it('keeps the goals when your progress can’t be read', async () => {
      session.me = ME;
      gql.mockImplementation(async (doc: unknown) => {
        if (String(doc).includes('query MyEventGiftProgress')) throw new Error('down');
        return { event: { ...EVENT, held: false, giftGoals: GOALS } };
      });
      show({ giftGoals: GOALS });
      await waitFor(() => expect(gql).toHaveBeenCalledWith(expect.anything(), { eventId: 'EV1' }));
      expect(screen.getByTestId('gift-goals').textContent).toContain('3 gifts');
      expect(screen.queryByText(/of 10 gifted/)).toBeNull();
    });

    it('has no section when the event has no goals', () => {
      show({});
      expect(screen.queryByTestId('gift-goals')).toBeNull();
    });
  });

  it('a missing event is the normal not-found state', () => {
    render(Page, { data: { slug: 'nope', event: null, meta: {} } as unknown as PageData });
    expect(screen.getByRole('heading', { name: 'Event not found.' })).toBeTruthy();
  });
});
