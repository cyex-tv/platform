import { existsSync, readdirSync } from 'node:fs';
import { resolve } from 'node:path';
import { describe, expect, it } from 'vitest';
import { article, ARTICLES, checkStatus, fromHash, HELP, POPULAR, related, search, statusText, summary, TAGS } from './articles';
import { PICTURED, picturesOf } from './pictures';
import { blocks, lines, plain } from './text';

const ROUTES = resolve(__dirname, '../../routes');
// A site path has a page when one of the route folders (plain or in a group) has a +page.svelte.
const routed = (path: string) => {
  const parts = path.split(/[?#]/)[0].split('/').filter(Boolean);
  if (parts[0] === 'help' && parts[1]) return !!article(parts[1]);
  return ['', '(tool)'].some((g) => existsSync(resolve(ROUTES, g, ...parts, '+page.svelte')));
};
const ids = (q: string, o = {}) => search(q, o).map((a) => a.id);

describe('help articles', () => {
  it('gives every article a unique address, a title, tags and a text', () => {
    const all = ARTICLES.map((a) => a.id);
    expect(new Set(all).size).toBe(all.length);
    for (const a of ARTICLES) {
      expect(a.id).toMatch(/^[a-z0-9-]+$/);
      expect(a.tags.length, a.id).toBeGreaterThan(0);
      expect(new Set(a.tags).size, a.id).toBe(a.tags.length);
      expect(a.text.length, a.id).toBeGreaterThan(40);
      expect(a.text.length, a.id).toBeLessThan(1200);
    }
  });

  it('keeps the addresses people already have', () => {
    for (const id of ['what-is-cyex-tv', 'emotes-not-showing', 'why-pending', 'personal-set', 'emote-modifiers', 'what-are-cosmetics', 'delete-account', 'takedown-request']) expect(article(id), id).toBeTruthy();
    expect(fromHash('#personal-set')).toBe('personal-set');
    expect(fromHash('#nope')).toBeNull();
    expect(fromHash('')).toBeNull();
  });

  it('links only to pages and articles that exist, or to https', () => {
    for (const a of ARTICLES)
      for (const s of lines(a.body).flat()) {
        if (!s.href) continue;
        if (s.href.startsWith('/')) expect(routed(s.href), `${a.id}: ${s.href}`).toBe(true);
        else expect(s.href).toMatch(/^https:\/\//);
      }
  });

  it('describes account deletion as it ships: self-serve, hidden immediately, 30 days to undo, "Deleted user"', () => {
    const t = article('delete-account')!.text;
    for (const part of ['hidden immediately', 'sign back in within 30 days to restore it', 'deleted user']) expect(t).toContain(part);
  });

  it('reads paragraphs, steps and lists', () => {
    const b = blocks('One\nline.\n\n1. First\n2. [Second](/help)\n\n- a\n- `b`');
    expect(b.map((x) => x.kind)).toEqual(['p', 'ol', 'ul']);
    expect(plain(b)).toBe('One line. First Second a b');
  });
});

describe('help search', () => {
  it('finds articles by what people type, the best first', () => {
    const first: [string, string][] = [
      ['cancel', 'manage-subscription'], ['how do i change my profile picture', 'profile-picture'], ['pfp', 'profile-picture'], ['banned', 'account-restricted'],
      ['7tv import', 'import-emotes'], ['christmas', 'seasonal-emotes'], ['refund', 'shop-payments-refunds'], ['report bug', 'report-a-bug'], ['email support', 'contact'],
      ['delete my account', 'delete-account'], ['font', 'name-fonts'], ['8 mb', 'what-files'], ['WIDE', 'emote-modifiers'],
    ];
    for (const [q, id] of first) expect(ids(q)[0], q).toBe(id);
    expect(ids('emotes not showing')[0]).toBe('emotes-not-showing');
  });

  it('needs every word, ignores filler, and lists everything when nothing is typed', () => {
    expect(ids('import zzzz')).toEqual([]);
    expect(ids('')).toHaveLength(ARTICLES.length);
    expect(ids('   ')).toHaveLength(ARTICLES.length);
    expect(ids('(.*[')).toHaveLength(ARTICLES.length);
  });

  it('narrows by tag and topic, alone or with a search', () => {
    for (const t of TAGS) expect(ids('', { tag: t.tag })).toHaveLength(t.n);
    for (const g of HELP) expect(ids('', { group: g.id })).toEqual(g.articles.map((a) => a.id));
    expect(ids('cancel', { tag: 'subscription' })).toContain('manage-subscription');
    expect(ids('cancel', { group: 'extension' })).toEqual([]);
  });

  it('suggests other articles, never itself, and shortens a text at a word', () => {
    for (const a of ARTICLES) {
      expect(related(a).map((x) => x.id)).not.toContain(a.id);
      expect(summary(a).length).toBeLessThanOrEqual(156);
    }
    expect(POPULAR.every(Boolean)).toBe(true);
  });
});

describe('service status', () => {
  it('reads the readiness check, and calls any failure down', async () => {
    const ok = (async () => new Response('{}', { status: 200 })) as typeof fetch;
    const bad = (async () => new Response('{}', { status: 503 })) as typeof fetch;
    const dead = (async () => { throw new TypeError('offline'); }) as typeof fetch;
    expect(await checkStatus('https://api.test', ok)).toBe(true);
    expect(await checkStatus('https://api.test', bad)).toBe(false);
    expect(await checkStatus('https://api.test', dead)).toBe(false);
    expect(statusText('down')).toMatch(/isn’t responding/);
  });
});

describe('help pictures', () => {
  it('belong to an article, say what they show, and exist in both themes', () => {
    const files = readdirSync(resolve(__dirname, '../../../static/help'));
    const used = new Set<string>();
    for (const id of PICTURED) {
      expect(article(id), id).toBeTruthy();
      for (const p of picturesOf(id)) {
        expect(p.alt.length, p.name).toBeGreaterThan(20);
        expect(p.width * p.height, p.name).toBeGreaterThan(0);
        for (const theme of ['dark', 'light']) used.add(`${p.name}-${theme}.webp`);
      }
    }
    expect([...used].sort()).toEqual(files.sort());
    expect(picturesOf('kick-support')).toEqual([]);
  });

  it('never share an address with an article', () => {
    // static/help/<name>-<theme>.webp and /help/<id> live under the same path.
    for (const a of ARTICLES) expect(a.id).not.toContain('.');
  });
});
