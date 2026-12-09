import { beforeEach, describe, expect, it, vi } from 'vitest';

vi.mock('$env/dynamic/public', () => ({ env: {} }));
const state = vi.hoisted(() => ({ browser: false }));
vi.mock('$app/environment', () => ({ get browser() { return state.browser; }, building: false, dev: false }));
const { post, get } = vi.hoisted(() => ({ post: vi.fn(async () => 'post'), get: vi.fn(async () => 'get') }));
vi.mock('$lib/api', async (orig) => ({ ...(await orig<typeof import('$lib/api')>()), gql: post, gqlPublic: get }));

const { gqlRead } = await import('./gql-read');
const { session } = await import('$lib/tool/session.svelte');
const doc = { toString: () => 'query A { a }' } as never;

beforeEach(() => {
  post.mockClear();
  get.mockClear();
  state.browser = false;
  session.me = null;
});

describe('gqlRead', () => {
  it('asks over cacheable GET on the server', async () => {
    expect(await gqlRead(doc, {})).toBe('get');
    expect(post).not.toHaveBeenCalled();
  });

  it('asks over GET in the browser while nobody is known to be signed in', async () => {
    state.browser = true;
    expect(await gqlRead(doc, {})).toBe('get');
  });

  it('asks over POST with the cookie in the browser once signed in, so private things show', async () => {
    state.browser = true;
    session.me = { id: 'A1' } as never;
    expect(await gqlRead(doc, {})).toBe('post');
    expect(get).not.toHaveBeenCalled();
  });

  it('never lets a signed-in session leak into the server render', async () => {
    session.me = { id: 'A1' } as never;
    expect(await gqlRead(doc, {})).toBe('get');
  });
});
