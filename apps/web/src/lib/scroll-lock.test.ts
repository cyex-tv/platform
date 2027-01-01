// A list that scrolls inside something else that scrolls keeps the scroll to itself: at its end the page or
// pop-up behind it stays where it is. So every rule that makes an area scroll up and down also says
// `overscroll-behavior`. Areas that only scroll sideways (overflow-x) are left alone: the page scrolls over them.
import { readFileSync, readdirSync } from 'node:fs';
import { join } from 'node:path';
import { expect, it } from 'vitest';

/** Text fields that grow with what is written: mostly nothing to scroll, and the page must move on over them. */
const FINE = ['src/lib/admin/NoteList.svelte: textarea'];

it('every area that scrolls up and down keeps its scroll to itself', () => {
  const loose: string[] = [];
  for (const f of readdirSync('src', { recursive: true }) as string[]) {
    if (!/\.(svelte|css)$/.test(f)) continue;
    const file = join('src', f).replaceAll('\\', '/');
    const text = readFileSync(file, 'utf8');
    const css = (file.endsWith('.css') ? text : (text.match(/<style[\s\S]*?<\/style>/g) ?? []).join('\n')).replace(/\/\*[\s\S]*?\*\//g, '');
    for (const [, name, body] of css.matchAll(/([^{}]+)\{([^{}]*)\}/g)) {
      if (!/(^|[;\s])overflow(-y)?:\s*(auto|scroll)/.test(body) || /overscroll-behavior/.test(body)) continue;
      const where = `${file}: ${name.trim().split('\n').pop()!.trim()}`;
      if (!FINE.includes(where)) loose.push(where);
    }
  }
  expect(loose).toEqual([]);
});
