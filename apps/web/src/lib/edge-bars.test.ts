// Nothing on the site is marked with a bar on one edge: what is picked, changed or important is a
// fill, a tint or an even ring. This reads the source and fails on a one-sided bar.
import { readdirSync, readFileSync, statSync } from 'node:fs';
import { join } from 'node:path';
import { expect, it } from 'vitest';

/** One-sided inset shadows, and borders of 2px or more on one side. */
const BAR = /inset\s+-?[1-9][\d.]*px\s+0\s+0|inset\s+0\s+-?[1-9][\d.]*px\s+0|border-(?:left|right|top|bottom|inline-start|inline-end|block-start|block-end):\s*(?:[2-9]|\d\d)[\d.]*px\s+(?!.*transparent)/;
/** The line sample in a chart's legend. */
const EXCEPTIONS = [/StatChart\.svelte: \.key /];

function files(dir: string): string[] {
  return readdirSync(dir).flatMap((n) => {
    const p = join(dir, n);
    if (statSync(p).isDirectory()) return n === 'node_modules' ? [] : files(p);
    return /\.(svelte|css)$/.test(n) ? [p] : [];
  });
}

it('has no bar on one edge anywhere in src', () => {
  const bad = files(join(__dirname, '..')).flatMap((f) =>
    readFileSync(f, 'utf8').split('\n').filter((l) => BAR.test(l)).map((l) => `${f}: ${l.trim()}`));
  expect(bad.filter((l) => !EXCEPTIONS.some((e) => e.test(l)))).toEqual([]);
  expect(BAR.test('box-shadow: inset 2px 0 0 var(--accent)')).toBe(true);
  expect(BAR.test('box-shadow: inset 0 0 0 1px var(--accent)')).toBe(false);
});
