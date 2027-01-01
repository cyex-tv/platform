// The name fonts of the cosmetics picker (ADR 0094): every font drawn on the account's own name, for
// subscribers to pick, one operation that names only the font.
import { fireEvent, render, screen, within } from '@testing-library/svelte';
import { print } from 'graphql';
import { beforeEach, describe, expect, it, vi } from 'vitest';

const fonts = [{ id: 'retro', name: 'Retro', url: 'https://cdn.test/r.woff2' }, { id: 'slab', name: 'Slab', url: 'https://cdn.test/s.woff2' }];
const h = vi.hoisted(() => ({ owned: null as any, sent: [] as { doc: string; vars: any }[] }));
vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$lib/api', async (orig) => ({
  ...(await orig<typeof import('$lib/api')>()),
  gql: vi.fn(async (doc: any, vars: any) => { h.sent.push({ doc: typeof doc === 'string' ? doc : doc.kind ? print(doc) : String(doc), vars }); return {}; }),
}));
vi.mock('$lib/cosmetics/store.svelte', async (orig) => ({
  ...(await orig<typeof import('$lib/cosmetics/store.svelte')>()),
  loadOwned: async () => h.owned,
  loadCatalog: async () => ({ badges: new Map(), paints: new Map(), fonts }),
  picked: (_id: string, o: any, pick: object) => ({ ...o, ...pick }),
}));
import { seedLook } from '$lib/cosmetics/store.svelte';
import CosmeticsPicker from './CosmeticsPicker.svelte';

const own = (over: object) => ({ account: { id: 'A', displayName: 'lumen_fox', avatar: null }, badges: [], paints: [], badgeId: null, paintId: null, fontId: null, canUseFonts: true, subscribed: true, subscriptionEndsAt: null, ...over });
const group = async () => within(await screen.findByRole('radiogroup', { name: 'Name font' }));

describe('picking a name font', () => {
  beforeEach(() => { h.sent.length = 0; });

  it('shows your name in each font and saves only the font', async () => {
    h.owned = own({});
    render(CosmeticsPicker, { accountId: 'A', mine: true, name: 'lumen_fox' });
    const g = await group();
    expect(g.getAllByText('lumen_fox', { selector: '.main .txt' })).toHaveLength(fonts.length);
    await fireEvent.click(g.getByRole('radio', { name: 'Retro' }));
    await vi.waitFor(() => expect(h.sent.some((s) => s.vars?.fontId === 'retro')).toBe(true));
    expect(h.sent.find((s) => s.vars?.fontId)!.doc).not.toMatch(/badgeId:|paintId:/);
    expect((g.getByRole('radio', { name: 'Retro' }) as HTMLInputElement).checked).toBe(true);
  });

  it('comes first, in your paint, else your role colour, else plain', async () => {
    const paint = { id: 'P1', name: 'Sunset', kind: 'LINEAR_GRADIENT', requiresSubscription: false, angle: 90, repeat: false, shape: 'CIRCLE', color: null, stops: [{ at: 0, color: '#ff7a3d' }, { at: 1, color: '#9b5cff' }], shadows: [], image: null };
    const first = async (id: string, over: object, nameColor: string | null) => {
      h.owned = own(over);
      seedLook(id, { badge: null, paint: null, nameColor });
      const { container, unmount } = render(CosmeticsPicker, { accountId: id, mine: true, name: 'lumen_fox' });
      await group();
      const cls = [...container.querySelector('.panel')!.querySelectorAll('.main .txt')].map((e) => e.className);
      const order = [...container.querySelectorAll('.bar h2')].map((e) => e.textContent);
      unmount();
      return { cls, order };
    };
    const painted = await first('F1', { paints: [paint], paintId: 'P1' }, '#e0484e');
    expect(painted.order).toEqual(['Name font', 'Badge', 'Paint']);
    expect(painted.cls.every((c) => c.includes('painted'))).toBe(true);
    const role = await first('F2', {}, '#e0484e');
    expect(role.cls.every((c) => c.includes('role'))).toBe(true);
    const plain = await first('F3', {}, null);
    expect(plain.cls.every((c) => c.includes('plain') && !c.includes('role'))).toBe(true);
  });

  it.each([true, false])('isn’t there at all without a subscription (your own profile: %s)', async (mine) => {
    // A font picked while subscribed is kept by the API and stays out of sight too.
    h.owned = own({ canUseFonts: false, subscribed: false, fontId: 'slab' });
    const { container } = render(CosmeticsPicker, { accountId: 'B', mine, name: 'lumen_fox' });
    await screen.findByRole('heading', { name: 'Badge' });
    await new Promise((r) => setTimeout(r, 20));
    expect(screen.queryByRole('radiogroup', { name: 'Name font' })).toBeNull();
    expect(container.textContent).not.toMatch(/font|Slab/i);
  });

  it('says so when the name has characters the fonts lack', async () => {
    h.owned = own({});
    render(CosmeticsPicker, { accountId: 'C', mine: true, name: 'キツネ' });
    await group();
    expect(screen.getByText(/characters these fonts don’t have/)).toBeTruthy();
  });
});
