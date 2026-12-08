import { describe, expect, it } from 'vitest';
import { accessParts, adminTabOfPath, canonicalAdminUser, knownSections, resolveSection, userTabs, type UserParts } from './user-tabs';

const all: UserParts = { moderation: true, roles: true, cosmetics: true, billing: true, content: true, activity: true };
const none: UserParts = { moderation: false, roles: false, cosmetics: false, billing: false, content: false, activity: false };

describe('the account page tabs', () => {
  it('groups roles and cosmetics under Access, with Billing a tab of its own', () => {
    expect(userTabs(all).map((t) => t.label)).toEqual(['Overview', 'Moderation', 'Access', 'Billing', 'Content', 'Activity']);
    expect(accessParts(all)).toEqual(['roles', 'cosmetics']);
  });
  it('shows Access when any one of its parts is allowed, and only those parts', () => {
    const roles = { ...none, roles: true };
    expect(userTabs(roles).map((t) => t.id)).toEqual(['overview', 'access']);
    expect(accessParts(roles)).toEqual(['roles']);
    expect(userTabs(none).map((t) => t.id)).toEqual(['overview']);
  });
  it('shows Billing only to those who may see it, and never inside Access', () => {
    expect(userTabs({ ...none, billing: true }).map((t) => t.id)).toEqual(['overview', 'billing']);
    expect(userTabs({ ...all, billing: false }).map((t) => t.id)).not.toContain('billing');
    expect(resolveSection('billing', all)).toEqual({ tab: 'billing', part: null });
    expect(resolveSection('billing', { ...all, billing: false })).toEqual({ tab: 'overview', part: null });
  });
  it('keeps the old addresses working: ?s=roles and ?s=cosmetics open Access at that part', () => {
    expect(resolveSection('roles', all)).toEqual({ tab: 'access', part: 'roles' });
    expect(resolveSection('cosmetics', all)).toEqual({ tab: 'access', part: 'cosmetics' });
    expect(resolveSection('access', all)).toEqual({ tab: 'access', part: null });
  });
  it('opens the first tab for nothing, something unknown or a part the viewer lacks', () => {
    expect(resolveSection(null, all)).toEqual({ tab: 'overview', part: null });
    expect(resolveSection('nope', all)).toEqual({ tab: 'overview', part: null });
    expect(resolveSection('billing', { ...all, billing: false })).toEqual({ tab: 'overview', part: null });
    expect(resolveSection('moderation', none)).toEqual({ tab: 'overview', part: null });
    expect(resolveSection('content', all)).toEqual({ tab: 'content', part: null });
  });
  it('lists every address that opens something, for the links on the overview', () => {
    expect(knownSections(all)).toEqual(['overview', 'moderation', 'access', 'billing', 'content', 'activity', 'roles', 'cosmetics']);
    expect(knownSections({ ...none, roles: true })).toEqual(['overview', 'access', 'roles']);
  });
});

describe('admin account tab addresses', () => {
  const to = (u: string) => canonicalAdminUser(new URL(`http://x${u}`));
  it('reads the tab from the path', () => {
    expect(adminTabOfPath('/admin/users/a1/billing')).toBe('billing');
    expect(adminTabOfPath('/admin/users/a1')).toBeNull();
  });
  it('leaves right addresses alone', () => {
    expect(to('/admin/users/a1')).toBeNull();
    expect(to('/admin/users/a1/billing?x=1')).toBeNull();
  });
  it('turns ?s=<tab> into the path, keeping other parameters', () => {
    expect(to('/admin/users/a1?s=billing&x=1')).toBe('/admin/users/a1/billing?x=1');
  });
  it('sends the old part addresses to Access at that part', () => {
    expect(to('/admin/users/a1?s=roles')).toBe('/admin/users/a1/access#roles');
    expect(to('/admin/users/a1/cosmetics')).toBe('/admin/users/a1/access#cosmetics');
  });
  it('sends an unknown tab to the bare address', () => {
    expect(to('/admin/users/a1/nope')).toBe('/admin/users/a1');
    expect(to('/admin/users/a1?s=nope')).toBe('/admin/users/a1');
  });
});
