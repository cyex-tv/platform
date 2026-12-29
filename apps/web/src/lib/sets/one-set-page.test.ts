// The old set editor under /me/sets is gone for good (owner, 2026/12/28; ADR 0107): no page, no link.
import { describe, expect, it } from 'vitest';

const sources = import.meta.glob(['../../**/*.{svelte,ts}', '!../../**/*.test.ts', '!../gql/**'], { query: '?raw', import: 'default', eager: true }) as Record<string, string>;
const files = Object.keys(sources);

describe('one page for a set', () => {
  it('has no page under /me/sets', () => {
    expect(files.length).toBeGreaterThan(200);
    expect(files.filter((f) => /\/me\/sets(\/|$)/.test(f))).toEqual([]);
  });
  it('links to it from nowhere', () => {
    expect(files.filter((f) => /\/me\/sets\b/.test(sources[f]))).toEqual([]);
  });
});
