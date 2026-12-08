// The redeem page has no link preview, with or without a code in the address (a shared code
// isn't shown off in a card): its load sets `meta: null` and the layout then renders no tags.
import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';
import { load } from './+page';

describe('redeem link preview', () => {
  it('the load asks for none', () => {
    expect(load()).toEqual({ meta: null });
  });

  it('the layout leaves every preview tag out for meta: null', () => {
    const layout = readFileSync(new URL('../+layout.svelte', import.meta.url), 'utf8');
    expect(layout).toMatch(/\{#if page\.data\.meta !== null\}<Meta /);
  });

  it('the page itself sets no description', () => {
    const page = readFileSync(new URL('./+page.svelte', import.meta.url), 'utf8');
    expect(page).not.toMatch(/name="description"/);
  });
});
