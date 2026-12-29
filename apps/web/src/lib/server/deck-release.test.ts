import { describe, expect, it, vi } from 'vitest';
import { API, DOWNLOADS, PINNED } from '$lib/home/deck-release';
import { deckRelease } from './deck-release';

const file = (v: string) => `${DOWNLOADS}v${v}/cyex-deck_${v}_x64-setup.exe`;
const list = (v: string) => [{ tag_name: `v${v}`, draft: false, prerelease: true, published_at: '2027-01-05T10:00:00Z', assets: [{ name: `cyex-deck_${v}_x64-setup.exe`, browser_download_url: file(v) }] }];
const answers = (body: unknown, status = 200) => vi.fn(async (_url: string | URL | Request) => Response.json(body, { status }));

describe('the newest cyex deck', () => {
  it('asks GitHub once for everyone, and again after an hour', async () => {
    let t = 0;
    const get = answers(list('9.0.1'));
    const release = deckRelease(get as unknown as typeof fetch, () => t);
    const newest = { url: file('9.0.1'), version: '9.0.1', prerelease: true };
    expect(await Promise.all([release(), release()])).toEqual([newest, newest]);
    t = 60 * 60 * 1000 - 1;
    await release();
    expect(get.mock.calls.map(([url]) => url)).toEqual([API]);
    t = 60 * 60 * 1000;
    await release();
    expect(get).toHaveBeenCalledTimes(2);
  });

  it('keeps the last known one when GitHub doesn’t answer or says no, and tries again soon', async () => {
    let t = 0;
    const get = vi.fn(async (): Promise<Response> => Response.json({ message: 'rate limited' }, { status: 403 }));
    const release = deckRelease(get as unknown as typeof fetch, () => t);
    expect(await release()).toEqual(PINNED);
    await release();
    expect(get).toHaveBeenCalledTimes(1);
    get.mockRejectedValue(new Error('offline'));
    t = 5 * 60 * 1000;
    expect(await release()).toEqual(PINNED);
    expect(get).toHaveBeenCalledTimes(2);
  });

  it('never goes back to an older release', async () => {
    const release = deckRelease(answers(list('0.0.1')) as unknown as typeof fetch, () => 0);
    expect(await release()).toEqual(PINNED);
  });
});
