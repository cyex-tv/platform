import { describe, expect, it, vi } from 'vitest';
import { PINNED } from '$lib/home/stores';
import { chromeVersion, firefoxVersion, storeVersions } from './store-versions';

const xml = (v: string) => `<?xml version="1.0" encoding="UTF-8"?><gupdate protocol="2.0"><app appid="x"><updatecheck status="ok" version="${v}"/></app></gupdate>`;
const answers = (chrome: string, firefox: string) => (async (url: string) => (String(url).includes('google') ? new Response(xml(chrome)) : Response.json({ current_version: { version: firefox } }))) as unknown as typeof fetch;

describe('store versions', () => {
  it('reads each store’s own answer', () => {
    expect(chromeVersion(xml('0.1.3'))).toBe('0.1.3');
    expect(chromeVersion('<?xml version="1.0"?><updatecheck status="noupdate"/>')).toBeNull();
    expect(firefoxVersion({ current_version: { version: '0.1.2' } })).toBe('0.1.2');
    expect(firefoxVersion({})).toBeNull();
    expect(firefoxVersion(null)).toBeNull();
  });

  it('asks once for everyone, and again after an hour', async () => {
    let t = 0;
    const get = vi.fn(answers('0.1.3', '0.1.4'));
    const versions = storeVersions(get, () => t);
    expect(await Promise.all([versions(), versions()])).toEqual([{ chrome: '0.1.3', firefox: '0.1.4' }, { chrome: '0.1.3', firefox: '0.1.4' }]);
    await versions();
    expect(get).toHaveBeenCalledTimes(2);
    t = 60 * 60 * 1000;
    await versions();
    expect(get).toHaveBeenCalledTimes(4);
  });

  it('keeps the last known version when a store is down, and tries again soon', async () => {
    let t = 0;
    const get = vi.fn(async () => { throw new Error('offline'); }) as unknown as typeof fetch;
    const versions = storeVersions(get, () => t);
    expect(await versions()).toEqual(PINNED);
    await versions();
    expect(get).toHaveBeenCalledTimes(2);
    t = 5 * 60 * 1000;
    await versions();
    expect(get).toHaveBeenCalledTimes(4);
  });
});
