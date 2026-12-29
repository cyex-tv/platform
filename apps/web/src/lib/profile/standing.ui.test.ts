// The Upload standing tab (ADR 0041, amendment 2): public on every profile, read with the public
// accountKarmaHistory; plain event words; paused and greyed out while staff granted instant approval.
import { cleanup, render, screen } from '@testing-library/svelte';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import type { KarmaFieldsFragment } from '$lib/gql/graphql';
import KarmaStanding from './KarmaStanding.svelte';
import StandingSection from './sections/StandingSection.svelte';
import { NOBODY, sectionsFor, profileTabs } from './rows';

const { gql } = vi.hoisted(() => ({ gql: vi.fn() }));
vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$lib/api', async (orig) => ({ ...(await orig<typeof import('$lib/api')>()), gql: (...a: unknown[]) => gql(...a), onSignedOut: () => () => {} }));

const karma = (over: Record<string, unknown> = {}) => ({
  points: 124, earnedPoints: 124, streak: 36, nextApprovalAdds: 3, threshold: 100, floor: -50, instantApproval: true,
  lastApprovedAt: '2026-11-27T10:00:00Z', nextDecayAt: '2026-12-28T10:00:00Z', paused: false, ...over,
});
const history = {
  events: [
    { at: '2026-11-27T10:00:00Z', kind: 'APPROVED', delta: 3, pointsAfter: 124, streakAfter: 36, emoteId: 'E1', emoteName: 'peepoWave', derived: false },
    { at: '2026-11-21T10:00:00Z', kind: 'DENIED', delta: -3, pointsAfter: 121, streakAfter: 0, emoteId: null, emoteName: null, derived: false },
    { at: '2026-10-01T10:00:00Z', kind: 'DECAY', delta: -10, pointsAfter: 124, streakAfter: 35, emoteId: null, emoteName: null, derived: false },
  ],
  series: [
    { at: '2026-10-01T10:00:00Z', points: 134 },
    { at: '2026-10-01T10:00:00Z', points: 124 },
    { at: '2026-11-21T10:00:00Z', points: 121 },
    { at: '2026-11-27T10:00:00Z', points: 124 },
    { at: '2026-11-30T10:00:00Z', points: 124 },
  ],
};

beforeEach(() => {
  gql.mockReset();
});

describe('the Upload standing tab', () => {
  it('is on every profile, signed out too', () => {
    expect(sectionsFor(NOBODY, true)).toContain('standing');
    expect(profileTabs('a1', NOBODY, 'uploads', '/users/a1', true).map((t) => t.label)).toContain('Standing');
  });

  it('shows someone else’s standing with plain words and points above 100', async () => {
    gql.mockResolvedValue({ accountKarma: karma(), accountKarmaHistory: history });
    render(StandingSection, { accountId: 'OTHER', mine: false });
    expect(await screen.findByText(/24 points above it/)).toBeTruthy();
    expect(String(gql.mock.calls[0][0])).toContain('accountKarmaHistory');
    expect(gql.mock.calls[0][1]).toMatchObject({ accountId: 'OTHER' });
    const changes = document.querySelector('.changes')!.textContent!;
    expect(changes).toContain('Emote approved');
    expect(changes).toContain('Unlisted');
    expect(changes).toContain('No uploads for 30 days');
    expect(changes).not.toMatch(/staff/i);
    expect(screen.queryByTestId('standing-paused')).toBeNull();
    expect(document.querySelector('.standing.paused')).toBeNull();
    expect(screen.queryByText(/Only you/)).toBeNull();
  });

  it('says it is paused and greys it out while staff granted instant approval', async () => {
    gql.mockResolvedValue({ accountKarma: karma({ points: 42, earnedPoints: 42, paused: true, nextDecayAt: null }), accountKarmaHistory: history });
    render(StandingSection, { accountId: 'OTHER', mine: false });
    expect((await screen.findByTestId('standing-paused')).textContent).toContain('Paused: instant approval granted by staff');
    expect(document.querySelector('.standing.paused')).toBeTruthy();
    expect(screen.getByText(/instant approval from staff/)).toBeTruthy();
  });

  it('counts the way to instant approval without the points from imports, and says so', async () => {
    const mixed = karma({ points: 130, earnedPoints: 40, streak: 0, instantApproval: false });
    gql.mockResolvedValue({ myKarma: mixed, myKarmaHistory: history });
    render(StandingSection, { accountId: 'ME', mine: true });
    expect((await screen.findByText(/more to instant approval/)).textContent).toMatch(/^60 points more to instant approval.*90 points from imports don’t count towards it\.$/);
    expect(screen.getByRole('meter', { name: 'Points toward instant approval' }).getAttribute('aria-valuenow')).toBe('40');
    // The points themselves are the whole number.
    expect(document.querySelector('.big')!.textContent).toBe('130 points');
    cleanup();

    render(KarmaStanding, { karma: mixed as unknown as KarmaFieldsFragment, breakdown: '/x' });
    expect(screen.getByText(/60 points to instant approval\. 90 points from imports don’t count towards it\./)).toBeTruthy();
    expect(screen.getByRole('meter').getAttribute('aria-valuenow')).toBe('40');
  });

  it('lists the amended rules', async () => {
    gql.mockResolvedValue({ myKarma: karma({ points: 10, earnedPoints: 10, instantApproval: false }), myKarmaHistory: history });
    render(StandingSection, { accountId: 'ME', mine: true });
    await screen.findByText('Listing denied or unlisted');
    expect(screen.getByText('Every 30 days without an upload or import, down to 0')).toBeTruthy();
    expect(screen.getAllByText('-3').length).toBeGreaterThan(0);
  });
});
