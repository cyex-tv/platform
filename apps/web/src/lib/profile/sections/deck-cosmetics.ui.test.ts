import { fireEvent, render, screen, waitFor, within } from '@testing-library/svelte';
import { beforeEach, describe, expect, it, vi } from 'vitest';

const IMG = (k: string) => [18, 36, 72].map((size) => ({ size, url: `https://img.example.test/${k}/${size}.png` }));
const deck = (picked: string | null) => ({
  available: true,
  twitchId: '141981764',
  picked,
  shown: picked ? [picked] : [],
  badges: [
    { id: 'founder', title: 'cyex founder', number: 37, animated: false, images: IMG('f'), animatedImages: [] },
    { id: 'supporter', title: 'Prism', number: null, animated: false, images: IMG('p'), animatedImages: [] },
  ],
  plus: { active: false, status: 'none', shown: true, live: [] },
});

const api = vi.hoisted(() => ({ available: true, refuse: false, calls: [] as { op: string; vars: any }[] }));
vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$lib/api', async (orig) => ({
  ...(await orig<typeof import('$lib/api')>()),
  gql: vi.fn(async (doc: any, vars: any) => {
    const op = String(doc).match(/(?:query|mutation)\s+(\w+)/)?.[1] ?? '';
    api.calls.push({ op, vars });
    if (op === 'MyDeckCosmetics') {
      if (!vars.twitchId) return { myDeckCosmetics: { ...deck(null), available: api.available, twitchId: null, badges: [] } };
      return { myDeckCosmetics: deck('founder') };
    }
    if (op === 'PickDeckBadge') {
      if (api.refuse) throw Object.assign(new Error("You don't have that badge."), { code: 'deck_refused' });
      return { pickDeckBadge: deck(vars.badge) };
    }
    return {};
  }),
}));
vi.mock('$lib/cosmetics/store.svelte', async (orig) => ({
  ...(await orig<typeof import('$lib/cosmetics/store.svelte')>()),
  loadOwned: async () => ({ account: { id: 'A', displayName: 'lumen_fox', avatar: null }, badgeId: null, paintId: null, subscribed: false, subscriptionEndsAt: null, badges: [], paints: [] }),
  picked: (_id: string, o: any) => o,
}));

import CosmeticsPicker from './CosmeticsPicker.svelte';
import { toasts } from '$lib/tool/notices.svelte';
import { session } from '$lib/tool/session.svelte';

beforeEach(() => {
  api.available = true;
  api.refuse = false;
  api.calls = [];
  session.me = { identities: [{ platform: 'TWITCH', platformUserId: '141981764', login: 'lumen_fox', displayName: 'lumen_fox', avatar: null }] } as any;
});

describe('the cyex.tv | cyex deck switch', () => {
  it('shows cyex.tv first and picked, and switches to the deck side', async () => {
    render(CosmeticsPicker, { accountId: 'A', mine: true, name: 'lumen_fox' });
    const group = await screen.findByRole('radiogroup', { name: 'Which cosmetics' });
    const [tv, dk] = within(group).getAllByRole('radio');
    expect(tv.textContent).toContain('cyex.tv');
    expect(tv.getAttribute('aria-checked')).toBe('true');
    expect(dk.textContent).toContain('cyex deck');
    await fireEvent.click(dk);
    const badges = await screen.findByRole('radiogroup', { name: 'Badge' });
    const rows = within(badges).getAllByRole('radio') as HTMLInputElement[];
    // None first, then the owned badges, as on the deck.
    expect(rows.map((r) => r.closest('label')!.textContent!.replace(/\s+/g, ' ').trim())).toEqual(['None', 'Founder #37', 'Prism']);
    expect(rows[1].checked).toBe(true);
    expect(screen.getByText('Only with cyex Plus.')).toBeTruthy();
  });

  it('saves a pick at once, and puts the old one back with the reason when refused', async () => {
    render(CosmeticsPicker, { accountId: 'A2', mine: true, name: 'lumen_fox' });
    await fireEvent.click(within(await screen.findByRole('radiogroup', { name: 'Which cosmetics' })).getAllByRole('radio')[1]);
    const badges = await screen.findByRole('radiogroup', { name: 'Badge' });
    const rows = () => within(badges).getAllByRole('radio') as HTMLInputElement[];
    await fireEvent.click(rows()[2]);
    await waitFor(() => expect(api.calls.some((c) => c.op === 'PickDeckBadge' && c.vars.badge === 'supporter' && c.vars.twitchId === '141981764')).toBe(true));
    await waitFor(() => expect(rows()[2].checked).toBe(true));
    api.refuse = true;
    await fireEvent.click(rows()[0]);
    await waitFor(() => expect(toasts.at(-1)?.text).toContain("You don't have that badge."));
    expect(rows()[2].checked).toBe(true);
    expect(rows()[0].checked).toBe(false);
  });

  it('is hidden when the API has no cyex deck link', async () => {
    api.available = false;
    render(CosmeticsPicker, { accountId: 'A3', mine: true, name: 'lumen_fox' });
    await waitFor(() => expect(api.calls.some((c) => c.op === 'MyDeckCosmetics')).toBe(true));
    await new Promise((r) => setTimeout(r, 0));
    expect(screen.queryByRole('radiogroup', { name: 'Which cosmetics' })).toBeNull();
  });

  it('asks to connect Twitch when none is linked', async () => {
    session.me = { identities: [{ platform: 'KICK', platformUserId: '4815162', login: 'k', displayName: 'k', avatar: null }] } as any;
    render(CosmeticsPicker, { accountId: 'A4', mine: true, name: 'lumen_fox' });
    await fireEvent.click(within(await screen.findByRole('radiogroup', { name: 'Which cosmetics' })).getAllByRole('radio')[1]);
    const link = await screen.findByRole('link', { name: /Connect Twitch/ });
    expect(link.getAttribute('href')).toContain('/v1/auth/twitch/login');
    expect(link.getAttribute('href')).toContain('link=true');
  });
});
