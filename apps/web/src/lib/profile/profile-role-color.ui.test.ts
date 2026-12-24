// Your own profile's border and name take the colour of your highest visible role that has one, even
// when the public answer kept in this browser is older than the roles.
import { render, waitFor } from '@testing-library/svelte';
import { beforeEach, describe, expect, it, vi } from 'vitest';

const gql = vi.hoisted(() => vi.fn());
vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$lib/api', async (orig) => ({ ...(await orig<typeof import('$lib/api')>()), gql: (...a: unknown[]) => gql(...a), onSignedOut: () => () => {} }));

import { looks } from '$lib/cosmetics/store.svelte';
import { forgetProfile, type PublicProfile } from './data.svelte';
import ProfileHeader from './ProfileHeader.svelte';
import { refreshRoleColors } from './role-refresh';

const BLUE = '#145aff';
const PINK = '#ff6fb5';
const role = (id: string, color: string | null, more = {}) => ({ id, name: id, public: true, invisible: false, color, ...more });
const profile = { identities: [], activeSets: [], editors: [], roles: [], roleColor: PINK } as unknown as PublicProfile;
const props = { account: { id: 'ME', displayName: 'sery' }, relation: { mine: true, perms: new Set<never>() }, profile, seed: { badge: null, paint: null, nameColor: PINK } };
const ring = (c: HTMLElement) => c.querySelector<HTMLElement>('.ring')!.style.background;
const op = (doc: unknown) => String(doc).match(/(?:query|mutation)\s+(\w+)/)?.[1];

let roles: ReturnType<typeof role>[] = [];
beforeEach(() => {
  forgetProfile();
  gql.mockReset().mockImplementation(async (doc: unknown) => {
    if (op(doc) === 'MyRoles') return { me: { roles } };
    if (op(doc) === 'AccountCosmetics') return { accountCosmetics: [{ accountId: 'ME', badge: null, paint: null, nameColor: BLUE }] };
    return {};
  });
});

describe('the role colour on your own profile', () => {
  it('skips the invisible top role and one without a colour, and beats an older answer', async () => {
    roles = [role('Owner', '#ff0000', { public: false, invisible: true }), role('Staff', null), role('Admin', BLUE), role('Subscriber', PINK)];
    const { container } = render(ProfileHeader, props);
    await waitFor(() => expect(ring(container)).toBe('rgb(20, 90, 255)'));
    expect(container.querySelector<HTMLElement>('h1 .txt')!.style.getPropertyValue('--nc-l')).toBe(BLUE);
  });

  it('asks again after a role changed', async () => {
    roles = [role('Subscriber', PINK)];
    const first = render(ProfileHeader, props);
    await waitFor(() => expect(gql.mock.calls.filter((c) => op(c[0]) === 'MyRoles').length).toBe(1));
    first.unmount();
    looks.ME = { badge: null, paint: null, nameColor: PINK };
    roles = [role('Admin', BLUE), role('Subscriber', PINK)];
    refreshRoleColors();
    await waitFor(() => expect(looks.ME.nameColor).toBe(BLUE));
    const { container } = render(ProfileHeader, props);
    await waitFor(() => expect(ring(container)).toBe('rgb(20, 90, 255)'));
  });
});
