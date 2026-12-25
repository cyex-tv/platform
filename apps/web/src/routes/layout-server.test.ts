import { describe, expect, it, vi } from 'vitest';

vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$app/environment', () => ({ building: false, browser: false, dev: false }));
vi.mock('$lib/api', async (orig) => ({ ...(await orig<typeof import('$lib/api')>()), gqlPublic: vi.fn(async () => ({ activeAnnouncement: null })) }));

const { LATEST } = await import('$lib/changelog/entries');
const { load } = await import('./+layout.server');
const run = (jar: Record<string, string>) =>
  (load as (e: unknown) => Promise<{ signedIn: boolean; latestChange: string }>)({ cookies: { get: (n: string) => jar[n] } });

describe('root layout data', () => {
  it('says whether the request carries a session, so a missing emote, set or event is a 404 only for someone who could not see more', async () => {
    expect((await run({})).signedIn).toBe(false);
    expect((await run({ cyex_tv_session: 'x' })).signedIn).toBe(true);
  });

  it('names the newest changelog entry', async () => {
    expect((await run({})).latestChange).toBe(LATEST.id);
  });
});
