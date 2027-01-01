// The public pages' +page.ts load functions: how they read the address, which calls they make,
// and what they hand the page when the API fails.
import { beforeEach, describe, expect, it, vi } from 'vitest';

vi.mock('$env/dynamic/public', () => ({ env: {} }));
const { gql } = vi.hoisted(() => ({ gql: vi.fn() }));
vi.mock('$lib/api', async (orig) => ({ ...(await orig<typeof import('$lib/api')>()), gql: (...a: unknown[]) => gql(...a), gqlPublic: (...a: unknown[]) => gql(...a) }));
vi.mock('$lib/components/emote/data', () => ({
  moreBy: vi.fn(async () => ['more']),
  channelsUsing: vi.fn(async () => ['channels']),
  trendingOf: vi.fn(async () => ['trending']),
}));

const { ApiError } = await import('$lib/api');
const { SEARCH, SEARCH_BY_OWNER, ACCOUNT_PROFILE, ACCOUNT_COSMETICS, EMOTE, PUBLIC_SET, SHOP_ITEMS, SHOP_LAYOUT, SHOP_STATUS } = await import('$lib/queries');
const { ROWS, UPLOAD_ROWS, MAX_COLUMNS, gridColumns, uploadColumns, perPageFor } = await import('$lib/components/browse/params');
const PER_PAGE = perPageFor(6);

const fetch = vi.fn() as unknown as typeof globalThis.fetch;
const at = (path: string) => new URL(`http://localhost${path}`);
// The load functions take SvelteKit's event; the tests pass only what they read.
const call = (load: unknown, event: Record<string, unknown>) =>
  (load as (e: unknown) => Promise<any>)({ fetch, url: at('/'), depends: vi.fn(), parent: async () => ({ searchColumns: null, signedIn: false }), ...event });

beforeEach(() => {
  gql.mockReset();
  gridColumns.set(6);
});

describe('/search', () => {
  const page = async () => (await import('./search/+page')).load;
  const emotes = (total: number, n = 2) => ({ searchEmotes: { total, items: Array.from({ length: n }, (_, i) => ({ id: `E${i}` })) } });

  it('reads the address into the query: text, sort, kind, tags', async () => {
    gql.mockResolvedValue(emotes(2));
    const out = await call(await page(), { url: at('/search?q=%20pog%20&sort=new&kind=animated&tag=cat&tag=dog') });
    expect(gql).toHaveBeenCalledTimes(1);
    const [doc, vars] = gql.mock.calls[0];
    expect(doc).toBe(SEARCH);
    expect(vars).toMatchObject({ query: 'pog', sort: 'NEW', animated: true, tags: ['cat', 'dog'], page: 1, perPage: PER_PAGE });
    expect(out.view).toMatchObject({ q: 'pog', sort: 'new', kind: 'animated' });
    expect(out.error).toBeNull();
  });

  it('a link with page=3 loads that one page of whole rows, with the total', async () => {
    gql.mockImplementation(async (_d: unknown, v: { page: number }) => ({ searchEmotes: { total: PER_PAGE * 2 + 1, items: [{ id: `p${v.page}` }] } }));
    const out = await call(await page(), { url: at('/search?q=a&page=3') });
    expect(PER_PAGE).toBe(6 * ROWS);
    expect(gql.mock.calls.map(([, v]) => v.page)).toEqual([3]);
    expect(gql.mock.calls[0][1]).toMatchObject({ perPage: 90 });
    expect(out.perPage).toBe(90);
    expect(out.view.page).toBe(3);
    expect(out.total).toBe(PER_PAGE * 2 + 1);
    expect(out.items.map((i: { id: string }) => i.id)).toEqual(['p3']);
  });

  it('clamps nonsense in the address instead of passing it on', async () => {
    gql.mockResolvedValue(emotes(0, 0));
    const out = await call(await page(), { url: at('/search?q=a&page=99999&sort=bogus&kind=nope') });
    expect(out.view.page).toBeLessThanOrEqual(1000);
    expect(gql.mock.calls[0][1]).toMatchObject({ sort: 'RELEVANCE', animated: null });
  });

  it('sizes the page for the columns the device remembered (the root load reads the cookie), else the server’s 8', async () => {
    gql.mockResolvedValue(emotes(5));
    gridColumns.set(null);
    await call(await page(), { url: at('/search'), parent: async () => ({ searchColumns: 11 }) });
    expect(gql.mock.calls[0][1]).toMatchObject({ perPage: perPageFor(11) });
    await call(await page(), { url: at('/search') });
    expect(gql.mock.calls[1][1]).toMatchObject({ perPage: perPageFor(8) });
    gridColumns.set(3);
    await call(await page(), { url: at('/search'), parent: async () => ({ searchColumns: 11 }) });
    expect(gql.mock.calls[2][1]).toMatchObject({ perPage: perPageFor(3) });
  });

  it('declares its dependency, so a resize asks again without the root load', async () => {
    gql.mockResolvedValue(emotes(1));
    const depends = vi.fn();
    await call(await page(), { url: at('/search'), depends });
    expect(depends).toHaveBeenCalledWith('app:search');
  });

  it('a page past the last one lands on the last page', async () => {
    gql.mockImplementation(async (_d: unknown, v: { page: number }) => ({ searchEmotes: { total: PER_PAGE * 2 + 1, items: v.page > 3 ? [] : [{ id: `p${v.page}` }] } }));
    // 2 x PER_PAGE + 1 emotes: three pages. The address is replaced with the last one, the pager then highlights it.
    await expect(call(await page(), { url: at('/search?q=a&page=9999') })).rejects.toMatchObject({ status: 307, location: '/search?q=a&page=3' });
    expect(gql.mock.calls.map(([, v]) => v.page)).toEqual([1000]);
    // The last page itself, and an empty result, stay where they are.
    const out = await call(await page(), { url: at('/search?page=3') });
    expect(out.view.page).toBe(3);
    gql.mockResolvedValue(emotes(0, 0));
    expect((await call(await page(), { url: at('/search?page=4') })).view.page).toBe(4);
  });

  it('hands over the API’s message, or a plain one, when the search fails', async () => {
    gql.mockRejectedValueOnce(new ApiError('Too many searches.', 'rate_limited'));
    const a = await call(await page(), { url: at('/search?q=a') });
    expect(a).toMatchObject({ error: 'Too many searches.', items: [], total: 0 });
    gql.mockRejectedValueOnce(new TypeError('network'));
    const b = await call(await page(), { url: at('/search?q=a') });
    expect(b.error).toBe('Search isn’t available right now.');
  });

  it('an old Users tab link lands on the emote search, the name kept, without asking for people', async () => {
    for (const [from, to] of [['/search?tab=users&q=ana&page=2', '/search?q=ana&page=2'], ['/search?tab=users', '/search']]) {
      try {
        await call(await page(), { url: at(from) });
        expect.unreachable();
      } catch (e) {
        expect(e).toMatchObject({ status: 308, location: to });
      }
    }
    expect(gql).not.toHaveBeenCalled();
  });
});

describe('/emotes redirects to /search with the query kept', () => {
  it('308', async () => {
    const { load } = await import('./emotes/+page');
    try {
      await call(load, { url: at('/emotes?q=pog&sort=top') });
      expect.unreachable();
    } catch (e) {
      expect(e).toMatchObject({ status: 308, location: '/search?q=pog&sort=top' });
    }
  });
});

const SNOW = '1314628736410763264';
const ULID = '01JD8X0000000000000000MEME';

const PROFILE = { account: { id: 'U1', displayName: 'nora' }, identities: [], activeSets: [] };

describe('/users/[id]', () => {
  const page = async () => {
    const { load } = await import('./users/[id]/[[tab]]/+page');
    // SvelteKit's event: the address and untrack, which these loads read.
    return (e: Record<string, unknown>) => (load as (e: unknown) => unknown)({ url: at(`/users/${(e.params as { id: string }).id}`), untrack: (f: () => unknown) => f(), ...e });
  };

  it('an old Collection link opens the Cosmetics tab, asking nothing', async () => {
    try {
      await call(await page(), { params: { id: 'U 1' }, url: at('/users/U%201?s=collection') });
      expect.unreachable();
    } catch (e) {
      expect(e).toMatchObject({ status: 308, location: '/users/U%201/cosmetics' });
    }
    expect(gql).not.toHaveBeenCalled();
  });

  it('an old ?s=<tab> link redirects to the tab’s path, keeping the other parameters', async () => {
    await expect(call(await page(), { params: { id: 'U1' }, url: at('/users/U1?s=sets&page=2&c=kick') })).rejects.toMatchObject({ status: 308, location: '/users/U1/sets?page=2&c=kick' });
    await expect(call(await page(), { params: { id: 'U1' }, url: at('/users/U1?s=avatar') })).rejects.toMatchObject({ status: 308, location: '/me/settings/picture' });
    expect(gql).not.toHaveBeenCalled();
  });

  it('an unknown tab, in the path or in ?s=, goes to the bare address', async () => {
    await expect(call(await page(), { params: { id: 'U1', tab: 'nope' }, url: at('/users/U1/nope?page=2') })).rejects.toMatchObject({ status: 308, location: '/users/U1?page=2' });
    await expect(call(await page(), { params: { id: 'U1' }, url: at('/users/U1?s=nope') })).rejects.toMatchObject({ status: 308, location: '/users/U1' });
    expect(gql).not.toHaveBeenCalled();
  });

  it('a direct load of /users/<id>/<tab> loads the page and stays', async () => {
    gql.mockImplementation(async (doc: unknown) =>
      doc === SEARCH_BY_OWNER ? { searchEmotes: { items: [], total: 0 } } : doc === ACCOUNT_PROFILE ? { accountProfile: PROFILE } : { accountCosmetics: [] },
    );
    await expect(call(await page(), { params: { id: 'U1', tab: 'sets' }, url: at('/users/U1/sets') })).resolves.toMatchObject({ id: 'U1' });
  });

  it('an unknown account is a real 404', async () => {
    gql.mockImplementation(async (doc: unknown) =>
      doc === SEARCH_BY_OWNER ? { searchEmotes: { items: [{ id: 'E1' }], total: 1 } } : doc === ACCOUNT_PROFILE ? { accountProfile: null } : { accountCosmetics: [] },
    );
    await expect(call(await page(), { params: { id: 'U9' } })).rejects.toMatchObject({ status: 404 });
  });

  it('asks for five rows: the widest first page, then the measured columns', async () => {
    gql.mockImplementation(async (doc: unknown) =>
      doc === SEARCH_BY_OWNER ? { searchEmotes: { items: [], total: 0 } } : doc === ACCOUNT_PROFILE ? { accountProfile: PROFILE } : { accountCosmetics: [] },
    );
    const load = await page();
    const asked = () => gql.mock.calls.find(([d]) => d === SEARCH_BY_OWNER)?.[1];
    const first = await call(load, { params: { id: 'U1' } });
    expect(asked()).toMatchObject({ page: 1, perPage: perPageFor(MAX_COLUMNS, UPLOAD_ROWS) });
    expect(first.uploadsPerPage).toBe(MAX_COLUMNS * UPLOAD_ROWS);
    gql.mockClear();
    await call(load, { params: { id: 'U1' }, url: at('/users/U1?page=3') });
    expect(asked()).toMatchObject({ page: 3, perPage: 8 * UPLOAD_ROWS });
    gql.mockClear();
    uploadColumns.set(6);
    await call(load, { params: { id: 'U1' }, url: at('/users/U1?page=3') });
    expect(asked()).toMatchObject({ page: 3, perPage: 6 * UPLOAD_ROWS });
    gql.mockClear();
    await call(load, { params: { id: 'U1' } });
    expect(asked()).toMatchObject({ page: 1, perPage: 6 * UPLOAD_ROWS });
    uploadColumns.set(null);
  });

  it('asks for the person’s emotes, profile and look by the id in the address', async () => {
    gql.mockImplementation(async (doc: unknown) => {
      if (doc === SEARCH_BY_OWNER) return { searchEmotes: { items: [{ id: 'E1' }], total: 1 } };
      if (doc === ACCOUNT_PROFILE) return { accountProfile: { account: { id: 'U1', displayName: 'nora' }, identities: [], activeSets: [] } };
      if (doc === ACCOUNT_COSMETICS) return { accountCosmetics: [{ accountId: 'U1', badge: { id: 'B', name: 'Badge' }, paint: 'P' }, { accountId: 'U2', badge: 'x', paint: 'y' }] };
    });
    const out = await call(await page(), { params: { id: 'U1' } });
    expect(gql.mock.calls.find(([d]) => d === SEARCH_BY_OWNER)?.[1]).toMatchObject({ owner: 'U1', page: 1, sort: 'TOP' });
    expect(gql.mock.calls.find(([d]) => d === ACCOUNT_COSMETICS)?.[1]).toEqual({ accountIds: ['U1'] });
    expect(out).toMatchObject({ id: 'U1', creator: { id: 'U1' }, look: { badge: { id: 'B', name: 'Badge' }, paint: 'P', nameColor: null }, total: 1, error: null });
    expect(out.meta).toMatchObject({ title: 'nora', url: 'https://cyex.tv/users/U1', noindex: false });
  });

  it('an old ULID link goes to the snowflake address, keeping the query', async () => {
    gql.mockImplementation(async (doc: unknown) =>
      doc === SEARCH_BY_OWNER ? { searchEmotes: { items: [], total: 0 } }
        : doc === ACCOUNT_PROFILE ? { accountProfile: { account: { id: SNOW, displayName: 'nora' }, identities: [], activeSets: [] } }
        : { accountCosmetics: [] },
    );
    await expect(call(await page(), { params: { id: ULID, tab: 'sets' }, url: at(`/users/${ULID}/sets?page=2`) })).rejects.toMatchObject({ status: 308, location: `/users/${SNOW}/sets?page=2` });
  });

  it('a snowflake address stays, and the look is found by that id', async () => {
    gql.mockImplementation(async (doc: unknown) =>
      doc === SEARCH_BY_OWNER ? { searchEmotes: { items: [], total: 0 } }
        : doc === ACCOUNT_PROFILE ? { accountProfile: { account: { id: SNOW, displayName: 'nora' }, identities: [], activeSets: [] } }
        : { accountCosmetics: [{ accountId: SNOW, badge: { id: 'B', name: 'Badge' }, paint: 'P' }] },
    );
    const out = await call(await page(), { params: { id: SNOW } });
    expect(out).toMatchObject({ id: SNOW, look: { badge: { id: 'B', name: 'Badge' }, paint: 'P' } });
    expect(out.meta.url).toBe(`https://cyex.tv/users/${SNOW}`);
  });

  it('a failure becomes the page’s error, not a throw', async () => {
    gql.mockRejectedValue(new ApiError('Down.', 'server'));
    expect(await call(await page(), { params: { id: 'U1' } })).toMatchObject({ id: 'U1', profile: null, items: [], error: 'Down.' });
    gql.mockRejectedValue(new Error('x'));
    expect((await call(await page(), { params: { id: 'U1' } })).error).toBe('Couldn’t load this page.');
  });
});

describe('/emotes/[id]', () => {
  const page = async () => (await import('./emotes/[id]/+page')).load;

  it('loads the emote and what goes beside it', async () => {
    const emote = { id: 'E1', name: 'pog', state: 'APPROVED', visibility: 'PUBLIC', animated: false, host: '', files: [], flags: { private: false, zeroWidth: false } };
    gql.mockResolvedValue({ emote });
    const out = await call(await page(), { params: { id: 'E1' } });
    expect(gql.mock.calls[0][0]).toBe(EMOTE);
    expect(gql.mock.calls[0][1]).toEqual({ id: 'E1' });
    expect(out).toMatchObject({ id: 'E1', emote, more: ['more'], channels: ['channels'], trending: ['trending'] });
    expect(out.meta).toMatchObject({ title: 'pog', url: 'https://cyex.tv/emotes/E1', noindex: false });
  });

  it('an old ULID link goes to the snowflake address, keeping the query', async () => {
    gql.mockResolvedValue({ emote: { id: SNOW, name: 'pog', state: 'APPROVED', visibility: 'PUBLIC', animated: false, host: '', files: [], flags: { private: false, zeroWidth: false } } });
    await expect(call(await page(), { params: { id: ULID }, url: at(`/emotes/${ULID}?tab=channels`) })).rejects.toMatchObject({ status: 308, location: `/emotes/${SNOW}?tab=channels` });
  });

  it('a snowflake address is not redirected, and its preview uses it', async () => {
    gql.mockResolvedValue({ emote: { id: SNOW, name: 'pog', state: 'APPROVED', visibility: 'PUBLIC', animated: false, host: '', files: [], flags: { private: false, zeroWidth: false } } });
    const out = await call(await page(), { params: { id: SNOW }, url: at(`/emotes/${SNOW}`) });
    expect(out.meta.url).toBe(`https://cyex.tv/emotes/${SNOW}`);
  });

  it('an unknown ULID is the not-found page, not a redirect', async () => {
    gql.mockResolvedValue({ emote: null });
    await expect(call(await page(), { params: { id: ULID }, url: at(`/emotes/${ULID}`) })).rejects.toMatchObject({ status: 404 });
  });

  it('no emote for a signed-out visitor is a real 404', async () => {
    gql.mockResolvedValue({ emote: null });
    await expect(call(await page(), { params: { id: 'E9' } })).rejects.toMatchObject({ status: 404 });
  });

  it('no emote for the server, signed in: the page asks again in the browser', async () => {
    gql.mockResolvedValue({ emote: null });
    expect(await call(await page(), { params: { id: 'E9' }, parent: async () => ({ signedIn: true }) })).toMatchObject({ id: 'E9', emote: null, more: [], channels: null, trending: null, meta: { noindex: true } });
  });

  it('an API failure is a 503 with its message', async () => {
    gql.mockRejectedValue(new ApiError('Down.', 'server'));
    await expect(call(await page(), { params: { id: 'E1' } })).rejects.toMatchObject({ status: 503, body: { message: 'Down.' } });
  });
});

describe('/sets/[id]', () => {
  const page = async () => (await import('./sets/[id]/+page')).load;

  it('loads a public set by id; a private one comes back as nothing', async () => {
    const set = { id: 'S1', name: 'Main', visibility: 'LISTED', capacity: 600, slotsUsed: 0, emotes: [] };
    gql.mockResolvedValue({ set });
    expect(await call(await page(), { params: { id: 'S1' } })).toMatchObject({ id: 'S1', set, meta: { title: 'Main', noindex: false } });
    expect(gql.mock.calls[0][0]).toBe(PUBLIC_SET);
    expect(gql.mock.calls[0][1]).toEqual({ id: 'S1', emotesUpTo: 2000 });
    gql.mockResolvedValue({ set: null });
    await expect(call(await page(), { params: { id: 'S2' } })).rejects.toMatchObject({ status: 404 });
    expect(await call(await page(), { params: { id: 'S2' }, parent: async () => ({ signedIn: true }) })).toMatchObject({ id: 'S2', set: null, meta: { noindex: true } });
  });

  it('a set too big for one answer comes without its emotes, and the server reads no pages of them', async () => {
    const set = { id: 'S1', name: 'Main', visibility: 'LISTED', capacity: 10000, slotsUsed: 6000, version: 4, emotes: [] };
    gql.mockResolvedValue({ set });
    expect(await call(await page(), { params: { id: 'S1' } })).toMatchObject({ set, meta: { title: 'Main', noindex: false } });
    expect(gql).toHaveBeenCalledTimes(1);
  });

  it('an old ULID link goes to the snowflake address, keeping the query; an unknown one is not found', async () => {
    gql.mockResolvedValue({ set: { id: SNOW, name: 'Main', visibility: 'LISTED', capacity: 600, slotsUsed: 0, emotes: [] } });
    await expect(call(await page(), { params: { id: ULID }, url: at(`/sets/${ULID}?q=fox`) })).rejects.toMatchObject({ status: 308, location: `/sets/${SNOW}?q=fox` });
    const out = await call(await page(), { params: { id: SNOW }, url: at(`/sets/${SNOW}`) });
    expect(out.meta.url).toBe(`https://cyex.tv/sets/${SNOW}`);
    gql.mockResolvedValue({ set: null });
    await expect(call(await page(), { params: { id: ULID }, url: at(`/sets/${ULID}`) })).rejects.toMatchObject({ status: 404 });
  });

  it('an API failure is a 503', async () => {
    gql.mockRejectedValue(new ApiError('Down.', 'server'));
    await expect(call(await page(), { params: { id: 'S1' } })).rejects.toMatchObject({ status: 503 });
  });
});

describe('/events/[slug]', () => {
  const page = async () => (await import('./events/[slug]/+page')).load;

  it('loads a public event', async () => {
    const event = { title: 'Launch', description: 'Earn it.' };
    gql.mockResolvedValue({ event });
    expect(await call(await page(), { params: { slug: 'launch' } })).toMatchObject({ slug: 'launch', event, meta: { title: 'Launch' } });
  });

  it('no event is a real 404 for a signed-out visitor, the browser asking again when signed in', async () => {
    gql.mockResolvedValue({ event: null });
    await expect(call(await page(), { params: { slug: 'x' } })).rejects.toMatchObject({ status: 404 });
    expect(await call(await page(), { params: { slug: 'x' }, parent: async () => ({ signedIn: true }) })).toMatchObject({ event: null, meta: { noindex: true } });
  });

  it('an API failure is a 503', async () => {
    gql.mockRejectedValue(new ApiError('Down.', 'server'));
    await expect(call(await page(), { params: { slug: 'x' } })).rejects.toMatchObject({ status: 503 });
  });
});

describe('/shop', () => {
  const page = async () => (await import('./shop/+page')).load;

  const STATUS = { paused: false, pausedAt: null, banner: null };
  // The banner this device closed comes from the site's own server (shop/closed).
  const site = vi.fn(async () => Response.json(3));

  const LAYOUT = { version: 4, rest: 'GRID', rows: [] };

  it('lists what is on sale as staff arranged it, with whether the shop is paused and its banner', async () => {
    gql.mockImplementation(async (q: unknown) => (q === SHOP_STATUS ? { shopStatus: STATUS } : q === SHOP_LAYOUT ? { shopLayout: LAYOUT } : { shopItems: [{ id: 'I1' }] }));
    expect(await call(await page(), { fetch: site })).toEqual({ items: [{ id: 'I1' }], layout: LAYOUT, status: STATUS, bannerClosed: 3, error: null });
    // A visitor's page asks only for what visitors may know.
    expect(gql.mock.calls.find((c) => c[0] === SHOP_LAYOUT)?.[1]).toEqual({ all: false });
    const items = gql.mock.calls.find((c) => c[0] === SHOP_ITEMS);
    expect(items?.[1]).toEqual({ all: false });
  });

  it('the status or the layout failing leaves the shop open, with no banner and its own order', async () => {
    gql.mockImplementation(async (q: unknown) => {
      if (q === SHOP_STATUS || q === SHOP_LAYOUT) throw new ApiError('x', 'server');
      return { shopItems: [{ id: 'I1' }] };
    });
    expect(await call(await page(), { fetch: site })).toEqual({ items: [{ id: 'I1' }], layout: null, status: null, bannerClosed: 3, error: null });
  });

  it('any failure of the items is one server problem: the page words it, and says offline only when the browser has no network', async () => {
    for (const e of [new ApiError('x', 'offline'), new ApiError('x', 'server'), new TypeError('x')]) {
      gql.mockImplementation(async (q: unknown) => {
        if (q === SHOP_STATUS) return { shopStatus: STATUS };
        throw e;
      });
      expect(await call(await page(), { fetch: site })).toEqual({ items: [], layout: null, status: STATUS, bannerClosed: 3, error: 'server' });
    }
  });

  it('no answer about the closed banner leaves the shop as it is', async () => {
    gql.mockImplementation(async (q: unknown) => (q === SHOP_STATUS ? { shopStatus: STATUS } : { shopItems: [] }));
    for (const down of [async () => new Response('', { status: 500 }), async () => { throw new TypeError('x'); }]) {
      expect(await call(await page(), { fetch: down })).toMatchObject({ bannerClosed: null, error: null });
    }
  });

  it('the server reads the closed banner from this device’s cookie', async () => {
    const { GET } = await import('./shop/closed/+server');
    const ask = (raw?: string) => (GET as unknown as (e: unknown) => Response)({ cookies: { get: () => raw } });
    expect(await ask('7').json()).toBe(7);
    expect(await ask().json()).toBeNull();
    expect(ask('7').headers.get('cache-control')).toBe('private, no-store');
  });
});

describe('/cosmetics', () => {
  it('redirects to the shop (the gallery is gone)', async () => {
    const { load } = await import('./cosmetics/+page');
    try {
      await call(load, {});
      expect.unreachable();
    } catch (e) {
      expect(e).toMatchObject({ status: 308, location: '/shop' });
    }
  });
});
