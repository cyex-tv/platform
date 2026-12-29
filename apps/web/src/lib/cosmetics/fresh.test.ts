import { beforeEach, describe, expect, it, vi } from 'vitest';

// The catalog the "server" answers with; each test sets it.
let answer: { badges: { id: string; name: string }[]; paints: { id: string; name: string }[] } = { badges: [], paints: [] };
const asked: { fetcher: unknown }[] = [];
let siteNames: { badgeId: string; siteName: string }[] | null = [];
const named = async () => {
  if (!siteNames) throw new Error('offline');
  return { badgeSiteNames: siteNames };
};
const forNames = (doc: unknown) => String(doc).includes('badgeSiteNames');
vi.mock('$lib/api', () => ({
  gql: vi.fn(async (doc: unknown) => (forNames(doc) ? named() : { cosmetics: answer })),
  gqlPublic: vi.fn(async (_doc: unknown, _vars: unknown, fetcher: unknown) => {
    if (forNames(_doc)) return named();
    asked.push({ fetcher });
    return { cosmetics: answer };
  }),
}));
const store = await import('./store.svelte');
const { givenSiteName } = await import('./site-name.svelte');
type Look = import('./store.svelte').Look;
const paint = (id: string, name: string) => ({ id, name }) as unknown as NonNullable<Look['paint']>;
const badge = (id: string, name: string) => ({ id, name }) as unknown as NonNullable<Look['badge']>;

beforeEach(() => store.forgetLooks());

describe('freshLook', () => {
  const catalog = { badges: new Map([['B', badge('B', 'new badge')]]), paints: new Map([['P', paint('P', 'new paint')]]) };

  it('swaps the badge and paint for their current versions', () => {
    const l = store.freshLook({ badge: badge('B', 'old'), paint: paint('P', 'old') }, catalog as never);
    expect(l.badge?.name).toBe('new badge');
    expect(l.paint?.name).toBe('new paint');
  });

  it('drops a deleted one to none, and keeps the same object when nothing changed', () => {
    expect(store.freshLook({ badge: null, paint: paint('GONE', 'x') }, catalog as never)).toEqual({ badge: null, paint: null });
    const same = { badge: null, paint: null };
    expect(store.freshLook(same, catalog as never)).toBe(same);
  });
});

describe('refreshCosmetics', () => {
  it('puts the edited paint into every look on the page', async () => {
    store.seedLook('A1', { badge: null, paint: paint('P', 'before') });
    store.seedLook('A2', { badge: null, paint: paint('P', 'before') });
    answer = { badges: [], paints: [{ id: 'P', name: 'after' }] };
    await store.refreshCosmetics();
    expect(store.looks.A1.paint?.name).toBe('after');
    expect(store.looks.A2.paint?.name).toBe('after');
  });
});

describe('the catalog request', () => {
  it('goes out as a public read that checks with the API once the catalog was dropped', async () => {
    asked.length = 0;
    store.forgetCatalog();
    await store.loadCatalog();
    expect(asked).toHaveLength(1);
    expect(asked[0].fetcher).not.toBe(fetch);
    await store.refreshCosmetics();
    expect(asked[1].fetcher).not.toBe(fetch);
  });
});

describe('the admin pages’ catalog', () => {
  it('is asked for signed in, so staff see paints nobody holds yet, and is dropped with the public one', async () => {
    const api = await import('$lib/api');
    const signedIn = vi.mocked(api.gql);
    signedIn.mockClear();
    asked.length = 0;
    store.forgetCatalog();
    answer = { badges: [], paints: [{ id: 'NEW', name: 'just made' }] };
    const c = await store.loadCatalog({ unreleased: true });
    expect(c.paints.get('NEW')?.name).toBe('just made');
    expect(signedIn).toHaveBeenCalledTimes(1);
    expect(asked).toHaveLength(0);
    // Kept for the visit, like the public one...
    await store.loadCatalog({ unreleased: true });
    expect(signedIn).toHaveBeenCalledTimes(1);
    // ...until staff change something.
    store.forgetCatalog();
    await store.loadCatalog({ unreleased: true });
    expect(signedIn).toHaveBeenCalledTimes(2);
  });
});

describe('loadSiteNames', () => {
  it('takes the names, and keeps them when asking fails', async () => {
    siteNames = [{ badgeId: 'B', siteName: 'First one' }];
    await store.loadSiteNames();
    expect(givenSiteName('B')).toBe('First one');
    siteNames = null;
    await store.loadSiteNames();
    expect(givenSiteName('B')).toBe('First one');
    siteNames = [];
    await store.loadSiteNames(true);
    expect(givenSiteName('B')).toBeNull();
  });
});
