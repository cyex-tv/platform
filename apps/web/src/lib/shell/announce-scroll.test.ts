import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';

const read = (rel: string) => readFileSync(new URL(rel, import.meta.url), 'utf8');

describe('announcement bar scrolls away', () => {
  it('only the header counts as stuck at the top', () => {
    expect(read('../../tokens.css')).toMatch(/--top-h:\s*var\(--nav-h\);/);
  });
  it('the bar is not sticky', () => {
    const css = read('./AnnouncementBar.svelte').split('<style>')[1];
    expect(css).not.toMatch(/position:\s*sticky/);
  });
});
