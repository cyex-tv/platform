// Admin links have no link preview: the admin layout sets `meta: null`, which every admin page
// inherits, and the root layout then renders no preview tags (see routes/redeem/no-preview.test.ts).
import { readdirSync, readFileSync, statSync } from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { describe, expect, it } from 'vitest';
import { load } from './+layout';

const here = fileURLToPath(new URL('.', import.meta.url));
const loads = (dir: string): string[] =>
  readdirSync(dir).flatMap((name) => {
    const path = join(dir, name);
    if (statSync(path).isDirectory()) return loads(path);
    return /^\+(page|layout)(\.server)?\.ts$/.test(name) ? [path] : [];
  });

describe('admin link preview', () => {
  it('the admin layout asks for none', () => {
    expect(load()).toMatchObject({ meta: null });
  });

  it('no admin page or layout load sets meta again', () => {
    for (const file of loads(here).filter((f) => !f.endsWith(join('admin', '+layout.ts')))) {
      expect(readFileSync(file, 'utf8'), file).not.toMatch(/\bmeta\s*:/);
    }
  });
});
