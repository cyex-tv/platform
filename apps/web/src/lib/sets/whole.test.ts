// Reading a whole set: a normal one takes one request, a very big one comes in pages, whole and in
// order, or not at all.
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

const { gql } = vi.hoisted(() => ({ gql: vi.fn() }));
vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$lib/api', async (orig) => ({ ...(await orig<typeof import('$lib/api')>()), gql: (...a: unknown[]) => gql(...a), onSignedOut: () => () => {} }));

const { ApiError } = await import('$lib/api');
const { session } = await import('$lib/tool/session.svelte');
const { PAGES_AT_ONCE, SET_PAGE, WHOLE_SET_SLOTS, readSet, restLine, wholeSet } = await import('./whole');

type Slot = { name: string; addedAt: string; emote: { id: string } };
const slot = (i: number, name = `e${i}`): Slot => ({ name, addedAt: new Date(1.7e12 + i * 1000).toISOString(), emote: { id: `E${i}` } });
const slots = (n: number) => Array.from({ length: n }, (_, i) => slot(i));

let n = 0;
/** One set as the API answers it; tests change it between and during the reads. */
let api: { id: string; version: number; emotes: Slot[] };
let asked: string[];
let running: number;
let most: number;
/** What a page does before it answers. */
let onpage: (page: number) => unknown;
let changes: Record<string, unknown> | null;

beforeEach(() => {
  api = { id: `S${++n}`, version: 3, emotes: [] };
  asked = [];
  running = most = 0;
  onpage = () => {};
  changes = null;
  session.known = true;
  session.me = null;
  gql.mockReset();
  gql.mockImplementation(async (doc: string, v: { id: string; page: number; perPage: number; emotesUpTo?: number }, fetcher?: typeof fetch) => {
    if (doc.includes('query PublicSet')) {
      asked.push('set');
      const cut = v.emotesUpTo != null && api.emotes.length > v.emotesUpTo;
      return { set: { id: api.id, version: api.version, slotsUsed: api.emotes.length, emotes: cut ? [] : [...api.emotes] } };
    }
    if (doc.includes('query SetChanges')) {
      asked.push('changes');
      return { setChanges: changes };
    }
    if (!doc.includes('query SetEmotes')) throw new Error(`unexpected ${doc.slice(0, 40)}`);
    expect(fetcher).toBeTypeOf('function');
    asked.push(`p${v.page}`);
    most = Math.max(most, ++running);
    try {
      await Promise.resolve();
      await onpage(v.page);
      const from = (v.page - 1) * v.perPage;
      return { setEmotes: { total: api.emotes.length, items: api.emotes.slice(from, from + v.perPage) } };
    } finally {
      running--;
    }
  });
});
afterEach(() => vi.useRealTimers());

const namesOf = (set: { emotes: readonly { name: string }[] } | null) => set?.emotes.map((m) => m.name);

describe('a normal set', () => {
  it('takes one request, up to the limit itself', async () => {
    for (const size of [0, 3, WHOLE_SET_SLOTS]) {
      asked = [];
      api.emotes = slots(size);
      expect(namesOf(await readSet(api.id))).toHaveLength(size);
      expect(asked).toEqual(['set']);
    }
  });
});

describe('a very big set', () => {
  it('comes whole and in order, a few pages at a time, whatever order they arrive in', async () => {
    api.emotes = slots(6050);
    onpage = async (page) => {
      for (let i = 0; i < (page * 7) % 5; i++) await Promise.resolve();
    };
    const parts: number[] = [];
    let last: string[] = [];
    const set = await readSet(api.id, {
      onpart: (emotes) => {
        // Every part goes on from the one before.
        const names = emotes.map((m) => m.name);
        expect(names.slice(0, last.length)).toEqual(last);
        last = names;
        parts.push(names.length);
      },
    });
    expect(namesOf(set)).toEqual(api.emotes.map((m) => m.name));
    expect(asked).toHaveLength(1 + Math.ceil(6050 / SET_PAGE));
    expect(new Set(asked).size).toBe(asked.length);
    expect(most).toBe(PAGES_AT_ONCE);
    expect(parts[0]).toBe(SET_PAGE);
    expect(parts.at(-1)).toBe(6050);
  });

  it('has no name twice when emotes are put back before the ones read', async () => {
    api.emotes = slots(3000);
    onpage = (page) => {
      if (page === 5) api.emotes = [slot(-1, 'back'), ...api.emotes];
    };
    const names = namesOf(await readSet(api.id))!;
    expect(new Set(names).size).toBe(names.length);
    for (const m of slots(3000)) expect(names).toContain(m.name);
  });

  it('is read again when an emote is taken out meanwhile, so none is missing', async () => {
    api.emotes = slots(3000);
    onpage = (page) => {
      if (page === 6 && api.emotes.length === 3000) api.emotes = api.emotes.slice(1);
    };
    const parts: number[] = [];
    const set = await readSet(api.id, { onpart: (e) => parts.push(e.length) });
    expect(namesOf(set)).toEqual(slots(3000).slice(1).map((m) => m.name));
    expect(parts).toEqual([...parts].sort((a, b) => a - b));
  });

  it('fails when it never holds still, and when it is gone', async () => {
    api.emotes = slots(3000);
    onpage = (page) => {
      if (page > 1) api.emotes = api.emotes.slice(1);
    };
    await expect(readSet(api.id)).rejects.toMatchObject({ code: 'busy' });
    onpage = () => {
      api.emotes = [];
    };
    await expect(readSet(api.id)).rejects.toMatchObject({ code: 'not_found' });
  });

  it('asks for a failed page once more, after a longer wait when the API says slow down', async () => {
    vi.useFakeTimers();
    api.emotes = slots(2500);
    let failed = false;
    onpage = (page) => {
      if (page !== 4 || failed) return;
      failed = true;
      throw new ApiError('Too many requests. Try again in a moment.', 'rate_limited');
    };
    const done = readSet(api.id);
    await vi.advanceTimersByTimeAsync(4900);
    expect(asked.filter((p) => p === 'p4')).toHaveLength(1);
    await vi.advanceTimersByTimeAsync(200);
    expect(namesOf(await done)).toHaveLength(2500);
    expect(asked.filter((p) => p === 'p4')).toHaveLength(2);
  });

  it('fails with the API’s words when a page fails twice, and starts afresh next time', async () => {
    vi.useFakeTimers();
    api.emotes = slots(6000);
    let down = true;
    onpage = (page) => {
      if (down && page === 3) throw new ApiError('Something broke.', 'server');
    };
    const done = readSet(api.id).then(() => 'whole', (e) => e);
    await vi.advanceTimersByTimeAsync(1100);
    expect(await done).toMatchObject({ message: 'Something broke.', code: 'server' });
    expect(asked.filter((p) => p === 'p3')).toHaveLength(2);
    down = false;
    vi.useRealTimers();
    expect(namesOf(await readSet(api.id))).toHaveLength(6000);
  });

  it('stops asking when its reader has moved on', async () => {
    api.emotes = slots(6000);
    const ctl = new AbortController();
    const parts: number[] = [];
    const done = readSet(api.id, { signal: ctl.signal, onpart: (e) => {
      parts.push(e.length);
      if (parts.length === 2) ctl.abort();
    } });
    await expect(done).rejects.toMatchObject({ code: 'aborted' });
    const then = asked.length;
    await new Promise((r) => setTimeout(r, 20));
    expect(asked).toHaveLength(then);
    expect(then).toBeLessThan(12);
    expect(parts).toHaveLength(2);
  });

  it('is read once for two readers, and goes on when one of them leaves', async () => {
    api.emotes = slots(4000);
    const ctl = new AbortController();
    const one = readSet(api.id, { signal: ctl.signal });
    const two = readSet(api.id, { onpart: (e) => e.length > 1000 && ctl.abort() });
    await expect(one).rejects.toMatchObject({ code: 'aborted' });
    expect(namesOf(await two)).toHaveLength(4000);
    expect(asked.filter((p) => p.startsWith('p'))).toHaveLength(20);
  });
});

describe('a very big set read before', () => {
  beforeEach(async () => {
    api.emotes = slots(3000);
    await readSet(api.id);
    asked = [];
  });

  it('is not read again while nothing changed', async () => {
    expect(namesOf(await readSet(api.id))).toHaveLength(3000);
    expect(asked).toEqual(['set']);
  });

  it('takes only what changed', async () => {
    api.version = 6;
    api.emotes = [...api.emotes, slot(3000)];
    changes = { version: 6, full: false, removedNames: ['e1', 'e7'], added: [slot(3000)], renamed: [slot(7, 'seven')], updated: [] };
    const names = namesOf(await readSet(api.id))!;
    expect(asked).toEqual(['set', 'changes']);
    expect(names).toHaveLength(3000);
    expect(names.slice(0, 8)).toEqual(['e0', 'e2', 'e3', 'e4', 'e5', 'e6', 'seven', 'e8']);
    expect(names.at(-1)).toBe('e3000');
    asked = [];
    await readSet(api.id);
    expect(asked).toEqual(['set']);
  });

  it('is read whole when the API can’t say what changed', async () => {
    api.version = 9;
    changes = { version: 9, full: true, removedNames: [], added: [], renamed: [], updated: [] };
    expect(namesOf(await readSet(api.id))).toHaveLength(3000);
    expect(asked.filter((p) => p.startsWith('p'))).toHaveLength(15);
  });

  it('is forgotten when someone else signs in', async () => {
    session.me = { id: 'ME' } as unknown as typeof session.me;
    await readSet(api.id);
    expect(asked).toHaveLength(16);
  });
});

it('leaves a set alone that came with its emotes', async () => {
  const set = { id: 'X', version: 1, slotsUsed: 2, emotes: slots(2) } as unknown as Parameters<typeof wholeSet>[0];
  expect(await wholeSet(set)).toBe(set);
  expect(gql).not.toHaveBeenCalled();
});

it('says how far it is, with the changing number last', () => {
  expect(restLine(1200, 6000, 'load')).toBe('Loading all 6.000 emotes. So far: 1.200');
  expect(restLine(1200, 6000, 'search')).toBe('Searching all 6.000 emotes. So far: 1.200');
  expect(restLine(1200, 6000, 'sort')).toBe('Sorts once all 6.000 are here. So far: 1.200');
  expect(restLine(1200, 6000, 'load', true)).toBe('Only 1.200 of 6.000 loaded.');
  expect(restLine(1200, 6000, 'search', true)).toBe('Only 1.200 of 6.000 searched.');
});
