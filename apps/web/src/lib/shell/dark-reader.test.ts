import { readFileSync } from 'node:fs';
import { expect, it } from 'vitest';

it('asks Dark Reader to leave every page alone, before any script runs', () => {
  const html = readFileSync(new URL('../../app.html', import.meta.url), 'utf8');
  const lock = html.indexOf('<meta name="darkreader-lock"');
  expect(lock).toBeGreaterThan(-1);
  expect(lock).toBeLessThan(html.indexOf('<script'));
});
