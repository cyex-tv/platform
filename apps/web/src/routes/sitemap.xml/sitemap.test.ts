import { describe, expect, it } from 'vitest';
import { existsSync, readFileSync } from 'node:fs';
import { ARTICLES } from '$lib/help/articles';
import { GET, _PAGES } from './+server';

const routes = new URL('../', import.meta.url);

describe('sitemap', () => {
  it('names only pages that exist and may be indexed', () => {
    for (const path of _PAGES) {
      const page = new URL(`.${path === '/' ? '/' : `${path}/`}+page.svelte`, routes);
      expect(existsSync(page), path).toBe(true);
      expect(readFileSync(page, 'utf8'), path).not.toContain('noindex');
    }
  });

  it('answers XML with full addresses, and robots.txt points at it', async () => {
    const res = await GET({} as Parameters<typeof GET>[0]);
    expect(res.headers.get('content-type')).toContain('application/xml');
    const body = await res.text();
    expect(body.match(/<loc>https?:\/\/[^<]+<\/loc>/g)).toHaveLength(_PAGES.length + ARTICLES.length);
    expect(readFileSync(new URL('../../static/robots.txt', routes), 'utf8')).toContain('Sitemap: https://cyex.tv/sitemap.xml');
  });
});
