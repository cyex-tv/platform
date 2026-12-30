// Activity lines about cosmetics (owner, 2026/12/09): "Changed paint from X to Y by <who>", without
// "the", always naming who did it (the account itself too), and a paint or badge in the line opens
// its preview like everywhere else.
import { cleanup, render, screen } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { afterEach, describe, expect, it, vi } from 'vitest';

vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$lib/api', async (orig) => ({ ...(await orig<typeof import('$lib/api')>()), gql: vi.fn(async () => ({})), gqlPublic: vi.fn(async () => ({})) }));
vi.mock('$lib/cosmetics/shop-lookup.svelte', () => ({ shop: { items: [], failed: false }, loadShop: async () => {} }));

import ActivityRows from './ActivityRows.svelte';
import type { ActivityItem } from './activity';
import type { Catalog } from '$lib/cosmetics/store.svelte';

const IMAGE = { id: 'IMG1', kind: 'BADGE', host: 'https://cdn.example.com/cosmetics/IMG1', animated: false, ready: true, width: 72, height: 72, files: [{ name: '1x.webp', width: 18, height: 18, isStatic: false }, { name: 'original.webp', width: 72, height: 72, isStatic: false }] };
const paint = (id: string, name: string) => ({ id, name, kind: 'LINEAR_GRADIENT', requiresSubscription: false, angle: 90, repeat: false, shape: 'CIRCLE', color: '#336699', stops: [{ at: 0, color: '#336699' }, { at: 1, color: '#993366' }], shadows: [], image: null });
const badge = (id: string, name: string) => ({ id, name, tooltip: name, requiresSubscription: false, image: IMAGE });
const catalog = {
  paints: new Map([['P1', paint('P1', 'Magenta Dreams')], ['P2', paint('P2', 'Christmas Spirit')]]),
  badges: new Map([['B1', badge('B1', 'Early')], ['B2', badge('B2', 'Founder')]]),
  fonts: [{ id: 'retro', name: 'Retro', url: '', licenseUrl: '' }, { id: 'pixel', name: 'Pixel', url: '', licenseUrl: '' }],
} as unknown as Catalog;

const item = (over: Partial<ActivityItem>): ActivityItem => ({
  id: 'L1', kind: 'cosmetics', at: '2026-12-09T10:00:00Z', actor: { id: 'A1', displayName: 'seryxx' }, set: null, emote: null,
  from: null, to: null, badge: null, paint: null, font: null, editor: null, ...over,
});

afterEach(() => cleanup());

/** The sentence as read: the previews' closed dialogs are not part of it. */
const said = () => {
  const li = screen.getByRole('listitem').cloneNode(true) as HTMLElement;
  li.querySelectorAll('dialog').forEach((d) => d.remove());
  return li.textContent?.replace(/\s+/g, ' ') ?? '';
};

describe('cosmetics lines in the activity feed', () => {
  it('reads "Changed paint from X to Y by <who>", naming the account itself', () => {
    render(ActivityRows, { items: [item({ paint: { fromId: 'P1', fromName: 'Magenta Dreams', toId: 'P2', toName: 'Christmas Spirit' } })], catalog });
    expect(said()).toMatch(/Changed paint from Magenta Dreams to Christmas Spirit by seryxx/);
    expect(said()).not.toMatch(/the paint/);
  });

  it('reads "Changed badge from X to Y" without "the"', () => {
    render(ActivityRows, { items: [item({ badge: { fromId: 'B1', fromName: 'Early', toId: 'B2', toName: 'Founder' } })], catalog });
    expect(said()).toMatch(/Changed badge from Early to Founder by seryxx/);
  });

  it('shows each badge before its name', () => {
    render(ActivityRows, { items: [item({ badge: { fromId: 'B1', fromName: 'Early', toId: 'B2', toName: 'Founder' } })], catalog });
    for (const name of ['Early', 'Founder']) {
      const button = screen.getByRole('button', { name: `Preview badge: ${name}` });
      expect(button.firstElementChild?.matches('img.badge')).toBe(true);
      expect(button.textContent?.trim()).toBe(name);
    }
  });

  it('opens the preview of a paint or badge named in the line', async () => {
    render(ActivityRows, { items: [item({ paint: { fromId: 'P1', fromName: 'Magenta Dreams', toId: 'P2', toName: 'Christmas Spirit' } })], catalog });
    await userEvent.click(screen.getByRole('button', { name: 'Preview paint: Christmas Spirit' }));
    expect(await screen.findByRole('dialog')).toBeTruthy();
  });

  it('names a font change, and opens the preview of a font', async () => {
    render(ActivityRows, { items: [item({ font: { fromId: 'retro', fromName: 'Retro', toId: 'pixel', toName: 'Pixel' } })], catalog });
    expect(said()).toMatch(/Changed font from Retro to Pixel by seryxx/);
    await userEvent.click(screen.getByRole('button', { name: 'Preview name font: Pixel' }));
    expect(await screen.findByRole('dialog')).toBeTruthy();
  });

  it('says none for a font taken off', () => {
    render(ActivityRows, { items: [item({ font: { fromId: 'retro', fromName: 'Retro', toId: null, toName: null } })], catalog });
    expect(said()).toMatch(/Changed font from Retro to none by seryxx/);
  });

  it('names everything changed at once', () => {
    const paint = { fromId: null, fromName: null, toId: 'P2', toName: 'Christmas Spirit' };
    const badge = { fromId: 'B1', fromName: 'Early', toId: 'B2', toName: 'Founder' };
    const font = { fromId: null, fromName: null, toId: 'pixel', toName: 'Pixel' };
    render(ActivityRows, { items: [item({ paint, badge, font })], catalog });
    expect(said()).toMatch(/Changed paint from none to Christmas Spirit, badge to Founder, and font to Pixel by seryxx/);
    cleanup();
    render(ActivityRows, { items: [item({ badge, font })], catalog });
    expect(said()).toMatch(/Changed badge from Early to Founder, and font to Pixel by seryxx/);
  });

  it('keeps plain names for a cosmetic the catalog does not know', () => {
    render(ActivityRows, { items: [item({ paint: { fromId: 'P9', fromName: 'Gone', toId: 'P2', toName: 'Christmas Spirit' } })], catalog });
    expect(screen.queryByRole('button', { name: /Preview paint: Gone/ })).toBeNull();
    expect(screen.getByRole('button', { name: 'Preview paint: Christmas Spirit' })).toBeTruthy();
  });
});
