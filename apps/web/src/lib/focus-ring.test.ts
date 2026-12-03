import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';

const tokens = readFileSync(new URL('../tokens.css', import.meta.url), 'utf8');

describe('focus ring', () => {
  it('is the text colour token in both themes', () => {
    const ring = tokens.match(/--focus-ring:\s*var\(--text\)/g) ?? [];
    expect(ring.length).toBe(2);
    expect(tokens).not.toMatch(/--focus-ring:\s*var\(--accent/);
  });
  it('is 2px with a 2px offset, inset inside menus, lists and dialogs', () => {
    expect(tokens).toMatch(/^:focus-visible \{ outline: 2px solid var\(--focus-ring\); outline-offset: 2px; \}/m);
    expect(tokens).toMatch(/\[role='listbox'\][^{]*:focus-visible \{ outline-offset: -2px; \}/);
  });
});
