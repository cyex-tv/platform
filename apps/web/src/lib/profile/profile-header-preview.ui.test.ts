import { render, screen } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { describe, expect, it, vi } from 'vitest';

const IMAGE = { id: 'IMG1', kind: 'BADGE', host: 'https://cdn.example.com/cosmetics/IMG1', animated: false, ready: true, width: 72, height: 72, files: [{ name: '1x.webp', width: 18, height: 18, isStatic: false }] };
const badge = { id: 'B1', name: 'Early', tooltip: 'Early', requiresSubscription: false, image: IMAGE };
const paint = { id: 'P1', name: 'Sunset', kind: 'LINEAR_GRADIENT', requiresSubscription: false, angle: 90, repeat: false, shape: 'CIRCLE', color: '#336699', stops: [{ at: 0, color: '#336699' }, { at: 1, color: '#993366' }], shadows: [], image: null };

vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$lib/api', async (orig) => ({ ...(await orig<typeof import('$lib/api')>()), gql: vi.fn(async () => ({})) }));
vi.mock('$lib/cosmetics/shop-lookup.svelte', () => ({ shop: { items: [], failed: false }, loadShop: async () => {} }));

import ProfileHeader from './ProfileHeader.svelte';

const relation = { mine: false, perms: new Set() } as any;
const account = { id: 'U1', displayName: 'quietoak', avatar: null };
let n = 0;
const mount = (seed: any) => render(ProfileHeader, { account: { ...account, id: `U${n++}` }, relation, profile: null, seed });

describe('the profile header', () => {
  it('opens the paint preview from the name and the badge preview from the badge, keeping the h1 the name', async () => {
    const user = userEvent.setup();
    mount({ paint, badge, nameColor: null });
    expect(screen.getByRole('heading', { level: 1 }).textContent?.trim()).toBe('quietoak');
    await user.click(screen.getByRole('button', { name: /quietoak/ }));
    expect((await screen.findByRole('dialog', { name: /^Paint preview/ })).textContent).toMatch(/Sunset/);
    await user.keyboard('{Escape}');
    expect(document.activeElement).toBe(screen.getByRole('button', { name: /quietoak/ }));
    await user.click(screen.getByRole('button', { name: 'Preview badge: Early' }));
    await screen.findByRole('dialog', { name: /^Badge preview/ });
  });
  it('names a long name in full as the heading title, not a short one', () => {
    const long = 'a_very_long_display_name_indeed';
    const { unmount } = render(ProfileHeader, { account: { ...account, id: 'L1', displayName: long }, relation, profile: null, seed: { paint: null, badge: null, nameColor: null } });
    expect(screen.getByRole('heading', { level: 1 }).getAttribute('title')).toBe(long);
    unmount();
    mount({ paint: null, badge: null, nameColor: null });
    expect(screen.getByRole('heading', { level: 1 }).hasAttribute('title')).toBe(false);
  });
  it('has nothing to click without a paint or a badge', () => {
    mount({ paint: null, badge: null, nameColor: null });
    expect(screen.queryByRole('button', { name: /quietoak/ })).toBeNull();
    expect(screen.queryByRole('button', { name: /Preview badge/ })).toBeNull();
  });
});
