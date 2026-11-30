// Earned event sets on the Emote sets tab (ADR 0044): after the personal card, yellow, sparkles, linking to the event page.
import { cleanup, render, screen } from '@testing-library/svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { forgetProfile } from '../data.svelte';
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
afterEach(cleanup);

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
});
