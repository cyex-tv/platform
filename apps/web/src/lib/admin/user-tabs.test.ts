import { describe, expect, it } from 'vitest';
import { accessParts, knownSections, resolveSection, userTabs, type UserParts } from './user-tabs';

const all: UserParts = { moderation: true, roles: true, cosmetics: true, billing: true, content: true, activity: true };
const none: UserParts = { moderation: false, roles: false, cosmetics: false, billing: false, content: false, activity: false };

describe('the account page tabs', () => {
  it('groups roles, cosmetics and billing under Access', () => {
    expect(userTabs(all).map((t) => t.label)).toEqual(['Overview', 'Moderation', 'Access', 'Content', 'Activity']);
    expect(accessParts(all)).toEqual(['roles', 'cosmetics', 'billing']);
  });
  it('shows Access when any one of its parts is allowed, and only those parts', () => {
    const billing = { ...none, billing: true };
    expect(userTabs(billing).map((t) => t.id)).toEqual(['overview', 'access']);
    expect(accessParts(billing)).toEqual(['billing']);
    expect(userTabs(none).map((t) => t.id)).toEqual(['overview']);
  });
  it('keeps the old addresses working: ?s=roles, ?s=cosmetics and ?s=billing open Access at that part', () => {
    expect(resolveSection('roles', all)).toEqual({ tab: 'access', part: 'roles' });
    expect(resolveSection('cosmetics', all)).toEqual({ tab: 'access', part: 'cosmetics' });
    expect(resolveSection('billing', all)).toEqual({ tab: 'access', part: 'billing' });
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
    expect(knownSections(all)).toEqual(['overview', 'moderation', 'access', 'content', 'activity', 'roles', 'cosmetics', 'billing']);
    expect(knownSections({ ...none, roles: true })).toEqual(['overview', 'access', 'roles']);
  });
});
