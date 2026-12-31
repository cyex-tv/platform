// Activity rows: the acting user is named like elsewhere on the site, as a link with no underline,
// and an emote added or removed is a link to its page. A row without an emote (deleted) has no link.
import { cleanup, render, screen } from '@testing-library/svelte';
import { afterEach, describe, expect, it, vi } from 'vitest';

vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$lib/api', async (orig) => ({ ...(await orig<typeof import('$lib/api')>()), gql: vi.fn(async () => ({})), gqlPublic: vi.fn(async () => ({})) }));
vi.mock('$lib/cosmetics/shop-lookup.svelte', () => ({ shop: { items: [], failed: false }, loadShop: async () => {} }));

import ActivityRows from './ActivityRows.svelte';
import EmoteActivityRows from '$lib/components/emote/EmoteActivityRows.svelte';
import { looks, type Look } from '$lib/cosmetics/store.svelte';
import type { ActivityItem } from './activity';

const emote = { id: 'E1', name: 'KEKW', picture: { host: 'https://cdn.example.com/e/E1', animated: false, files: [] } };
const item = (over: Partial<ActivityItem>): ActivityItem => ({
  id: 'L1', kind: 'added', at: '2026-12-09T10:00:00Z', actor: { id: 'A1', displayName: 'seryxx' }, set: { id: 'S1', name: 'Main' }, emote,
  from: null, to: null, badge: null, paint: null, font: null, editor: null, ...over,
});

afterEach(() => cleanup());

describe('activity row links', () => {
  it('links the emote added to or removed from a set to its page', () => {
    render(ActivityRows, { items: [item({}), item({ id: 'L2', kind: 'removed' })] });
    const links = screen.getAllByRole('link', { name: /KEKW/ });
    expect(links).toHaveLength(2);
    for (const a of links) expect(a.getAttribute('href')).toBe('/emotes/E1');
  });

  it('keeps the emote name plain when the emote is gone', () => {
    render(ActivityRows, { items: [item({ emote: null })] });
    expect(screen.queryByRole('link', { name: /KEKW/ })).toBeNull();
    expect(screen.getByRole('link', { name: 'Main' }).getAttribute('href')).toBe('/sets/S1');
  });

  it('names the actor as a profile link without the underline class', () => {
    render(ActivityRows, { items: [item({})] });
    const who = screen.getByRole('link', { name: /seryxx/ });
    expect(who.getAttribute('href')).toBe('/users/A1');
    expect(who.classList.contains('who')).toBe(true);
  });

  it('does the same on the emote page rows', () => {
    render(EmoteActivityRows, { items: [item({})], name: 'KEKW' });
    const who = screen.getByRole('link', { name: /seryxx/ });
    expect(who.classList.contains('who')).toBe(true);
  });
});

describe('names in the activity', () => {
  it.each([['a profile', ActivityRows, {}], ['an emote', EmoteActivityRows, { name: 'KEKW' }]])('show the role color only, no badge, paint or name font: %s', (_, rows, more) => {
    const dressed = {
      badge: { id: 'B1', name: 'Founder', tooltip: 'Founder', image: { host: 'https://cdn.example.com/b/B1', animated: false, files: [] } },
      paint: { id: 'P1', name: 'Magenta', kind: 'LINEAR', angle: 90, repeat: false, stops: [{ at: 0, color: '#ff00ff' }, { at: 1, color: '#00ffff' }], shadows: [] },
      fontId: 'pixel', nameColor: '#e05a5a',
    };
    const plain = { badge: null, paint: null, fontId: null, nameColor: '#e05a5a' };
    const drawn = (look: object) => {
      looks.A1 = look as unknown as Look;
      const { container } = render(rows as typeof ActivityRows, { items: [item({})], ...more } as never);
      const html = container.querySelector('a.who')!.innerHTML;
      cleanup();
      return html;
    };
    const html = drawn(dressed);
    expect(html).toBe(drawn(plain));
    expect(html).not.toBe(drawn({ ...plain, nameColor: null }));
    delete looks.A1;
  });
});

describe('hostile names, IDs and colors in the activity', () => {
  it.each([['a profile', ActivityRows, {}], ['an emote', EmoteActivityRows, { name: 'KEKW' }]])('stay text, inside the site, and out of the styles: %s', (_, rows, more) => {
    const id = '../../admin?x="><script>';
    const name = '<img src=x onerror=alert(1)>\u202Eevil';
    for (const nameColor of ['red;background:url(https://evil.example/x)', '#fff;} body{display:none', 'url(https://evil.example/x)', 'var(--x)']) {
      looks[id] = { badge: null, paint: null, fontId: null, nameColor } as unknown as Look;
      const { container } = render(rows as typeof ActivityRows, { items: [item({ actor: { id, displayName: name } })], ...more } as never);
      const who = container.querySelector('a.who')!;
      expect(who.querySelector('img, script')).toBeNull();
      expect(who.textContent).toContain('<img src=x onerror=alert(1)>');
      expect(who.textContent).not.toContain('\u202E');
      expect(who.getAttribute('href')).toBe(`/users/${encodeURIComponent(id)}`);
      expect(who.innerHTML).not.toMatch(/evil\.example|display:\s*none|var\(--x\)/);
      cleanup();
      delete looks[id];
    }
  });
});
