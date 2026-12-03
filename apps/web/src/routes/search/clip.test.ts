import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';

const source = readFileSync(new URL('./+page.svelte', import.meta.url), 'utf8');

describe('search results clip', () => {
  it('only applies once the page has scripts (the grid is measured by script)', () => {
    const rules = source.split('\n').filter((l) => /\.results\.clip\s*\{/.test(l));
    expect(rules.length).toBeGreaterThan(0);
    for (const rule of rules) expect(rule).toContain(':global(html.js)');
  });
});
