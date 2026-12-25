import { readFileSync } from 'node:fs';
import { expect, it } from 'vitest';

// A closed dialog keeps its content in the page, so what still loads in there must not count.
it('hides the footer only while the page itself is loading', () => {
  const css = readFileSync('src/routes/+layout.svelte', 'utf8');
  const waits = /:global\((main:has\(.*\)) \+ \.footer\)/.exec(css)![1]!;
  const page = (inner: string) => {
    document.body.innerHTML = `<main>${inner}</main>`;
    return document.querySelector('main')!.matches(waits);
  };
  expect(page('<ul aria-busy="true"></ul>')).toBe(true);
  expect(page('<p>ready</p>')).toBe(false);
  expect(page('<dialog><ul aria-busy="true"></ul></dialog>')).toBe(false);
});
