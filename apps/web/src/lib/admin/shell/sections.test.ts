import { describe, expect, it, vi } from 'vitest';
vi.mock('$app/navigation', () => ({ goto: vi.fn() }));
vi.mock('$app/state', () => ({ page: { url: new URL('http://x/admin') } }));
import { adminRail, sectionFor, SECTIONS, visibleSections } from './sections';
import { isAdmin } from '$lib/tool/session.svelte';
import { PERMISSION_GROUPS } from '../permissions';
import { fits } from './fit';
import { withParam } from '../ui/pick';

const only = (...perms: string[]) => (p: string) => perms.includes(p);
const rows = (groups: ReturnType<typeof adminRail>) => groups.flatMap((g) => g.items.map((i) => i.href));

describe('admin sections', () => {
  it('opens a section for any one of its permissions', () => {
    expect(rows(adminRail(only('emotes.takedown'), {}, '/admin'))).toEqual(['/admin', '/admin/reports']);
    expect(rows(adminRail(only('emotes.review'), {}, '/admin'))).toEqual(['/admin', '/admin/review', '/admin/reports']);
  });
  it('lists Bug reports for bugs.view or bugs.manage, with its own count', () => {
    for (const p of ['bugs.view', 'bugs.manage']) expect(rows(adminRail(only(p), {}, '/admin'))).toEqual(['/admin', '/admin/bugs']);
    expect(rows(adminRail(only('reports.manage'), {}, '/admin'))).not.toContain('/admin/bugs');
    const g = adminRail(only('bugs.view'), { bugs: 7 }, '/admin');
    expect(g.flatMap((x) => x.items).find((i) => i.href === '/admin/bugs')).toMatchObject({ label: 'Bug reports', count: 7 });
    expect(SECTIONS.find((s) => s.label === 'Tickets')?.items.find((i) => i.href === '/admin/bugs')).toMatchObject({ count: 'bugs', urgent: true });
  });
  it('lists Offline screens under Tickets for either of its permissions', () => {
    for (const p of ['offline_screens.remove', 'offline_screens.restrict']) expect(rows(adminRail(only(p), {}, '/admin'))).toEqual(['/admin', '/admin/offline-screens', '/admin/users']);
    expect(rows(adminRail(only('reports.manage', 'avatars.remove'), {}, '/admin'))).not.toContain('/admin/offline-screens');
  });
  it('lists Blocked files under Tickets for whoever may see them, not for whoever takes emotes down', () => {
    expect(rows(adminRail(only('emotes.blocks_view'), {}, '/admin'))).toEqual(['/admin', '/admin/blocked-files']);
    expect(rows(adminRail(only('emotes.takedown', 'emotes.review'), {}, '/admin'))).not.toContain('/admin/blocked-files');
    // The API shows the list for the first one only; this one alone has nothing to unblock.
    expect(rows(adminRail(only('emotes.blocks_lift'), {}, '/admin'))).toEqual(['/admin']);
    expect(SECTIONS.find((g) => g.label === 'Tickets')?.items.map((i) => i.href)).toContain('/admin/blocked-files');
  });
  it('lists Campaigns for its own permissions only', () => {
    for (const p of ['campaigns.view', 'campaigns.edit', 'campaigns.delete']) expect(rows(adminRail(only(p), {}, '/admin'))).toEqual(['/admin', '/admin/campaigns']);
    expect(rows(adminRail(only('cosmetics.badges'), {}, '/admin'))).toEqual(['/admin', '/admin/cosmetics/badges']);
    expect(rows(adminRail(only('shop.status'), {}, '/admin'))).toEqual(['/admin', '/admin/shop/status']);
    expect(rows(adminRail(only('campaigns.manage'), {}, '/admin'))).toEqual(['/admin', '/admin/campaigns']);
    expect(rows(adminRail(only('codes.manage'), {}, '/admin'))).not.toContain('/admin/campaigns');
  });
  it('lists Name rules under People for names.settings only', () => {
    expect(rows(adminRail(only('names.settings'), {}, '/admin'))).toEqual(['/admin', '/admin/names']);
    expect(rows(adminRail(only('standing.settings'), {}, '/admin'))).not.toContain('/admin/names');
    expect(SECTIONS.find((g) => g.label === 'People')?.items.map((i) => i.href)).toContain('/admin/names');
  });
  it('lists Statistics under System for stats.view only', () => {
    expect(rows(adminRail(only('stats.view'), {}, '/admin'))).toEqual(['/admin', '/admin/stats']);
    expect(rows(adminRail(only('shop.orders', 'audit.view'), {}, '/admin'))).not.toContain('/admin/stats');
    expect(SECTIONS.find((g) => g.label === 'System')?.items.map((i) => i.href)).toContain('/admin/stats');
  });
  it('lists Standing under People for standing.settings only', () => {
    expect(rows(adminRail(only('standing.settings'), {}, '/admin'))).toEqual(['/admin', '/admin/standing']);
    expect(rows(adminRail(only('users.karma', 'users.karma_reset'), {}, '/admin'))).not.toContain('/admin/standing');
    expect(SECTIONS.find((g) => g.label === 'People')?.items.map((i) => i.href)).toContain('/admin/standing');
  });
  it('lets anyone holding a permission of a section into the admin pages', () => {
    const all = PERMISSION_GROUPS.flatMap((g) => g.items.map((p) => p.key));
    const shut = all.filter((p) => rows(adminRail(only(p), {}, '/admin')).length > 1 && !isAdmin({ permissions: [p] }));
    expect(shut).toEqual([]);
  });
  it('keeps Overview for everyone and drops empty groups', () => {
    const g = adminRail(only(), {}, '/admin');
    expect(g).toHaveLength(1);
    expect(g[0].items[0]).toMatchObject({ href: '/admin', current: true });
  });
  it('marks the current row by the longest prefix, Overview only exactly', () => {
    const g = adminRail(() => true, {}, '/admin/review/reasons');
    const cur = g.flatMap((x) => x.items).filter((i) => i.current).map((i) => i.href);
    expect(cur).toEqual(['/admin/review']);
  });
  it('puts the counts on their rows', () => {
    const g = adminRail(() => true, { review: 12, codes: 3 }, '/admin');
    const by = Object.fromEntries(g.flatMap((x) => x.items).map((i) => [i.href, i.count]));
    expect(by['/admin/review']).toBe(12);
    expect(by['/admin/shop/codes']).toBe(3);
    expect(by['/admin/users']).toBeUndefined();
  });
  it('gives every section a line for the overview and a unique address', () => {
    const all = SECTIONS.flatMap((g) => g.items);
    expect(new Set(all.map((s) => s.href)).size).toBe(all.length);
    for (const s of all) expect(s.text.length).toBeGreaterThan(10);
  });
  it('opens a page for a finer permission of its area, and not the siblings', () => {
    expect(rows(adminRail(only('codes.create'), {}, '/admin'))).toEqual(['/admin', '/admin/shop/codes']);
    expect(rows(adminRail(only('codes.view'), {}, '/admin'))).toEqual(['/admin', '/admin/shop/codes']);
    expect(rows(adminRail(only('shop.items_delete'), {}, '/admin'))).toEqual(['/admin', '/admin/shop/items']);
    expect(rows(adminRail(only('events.gift_goals'), {}, '/admin'))).toEqual(['/admin', '/admin/events']);
    expect(rows(adminRail(only('cosmetics.delete'), {}, '/admin'))).toEqual(['/admin', '/admin/cosmetics/paints', '/admin/cosmetics/badges']);
    expect(rows(adminRail(only('roles.limits'), {}, '/admin'))).toEqual(['/admin', '/admin/roles']);
    for (const p of ['users.notes_view', 'users.notes_add', 'users.notes_delete'])
      expect(rows(adminRail(only(p), {}, '/admin'))).toEqual(['/admin', '/admin/users']);
  });
  it('lists Messages for sending or viewing, and not for withdrawing alone', () => {
    for (const p of ['users.message', 'users.messages_view']) expect(rows(adminRail(only(p), {}, '/admin'))).toEqual(['/admin', '/admin/users', '/admin/messages']);
    expect(rows(adminRail(only('users.messages_withdraw'), {}, '/admin'))).toEqual(['/admin']);
    expect(rows(adminRail(only('users.view'), {}, '/admin'))).not.toContain('/admin/messages');
    expect(SECTIONS.find((g) => g.label === 'People')?.items.map((i) => i.href)).toContain('/admin/messages');
  });
  it('lists Developer apps under System for its own permissions only', () => {
    for (const p of ['apps.view', 'apps.scopes', 'apps.revoke']) expect(rows(adminRail(only(p), {}, '/admin'))).toEqual(['/admin', '/admin/apps']);
    expect(rows(adminRail(only('apps.register', 'users.api_tokens'), {}, '/admin'))).not.toContain('/admin/apps');
  });
  it('lists only what the permissions open', () => {
    expect(visibleSections(only('audit.view')).map((g) => g.label)).toEqual(['System']);
  });
  it('names the section of a deeper page', () => {
    expect(sectionFor('/admin/cosmetics/paints/abc/studio')?.label).toBe('Paints');
    expect(sectionFor('/admin/users/123')?.label).toBe('Users');
    expect(sectionFor('/admin')).toBeNull();
  });
});

// AGENTS.md: every new admin page or staff action gets permissions of its own, split by view, change
// and revoke. These are the ones that opened two pages before the rule. Don't add to them: give the
// new page its own permission.
const SHARED: Record<string, { pages: string[]; why: string }> = {
  'emotes.review': { pages: ['/admin/review', '/admin/reports'], why: 'Reviewers also handle emote reports.' },
  'cosmetics.manage': { pages: ['/admin/cosmetics/paints', '/admin/cosmetics/badges'], why: 'Covers badges and paints alike.' },
  'cosmetics.delete': { pages: ['/admin/cosmetics/paints', '/admin/cosmetics/badges'], why: 'Covers badges and paints alike.' },
  'cosmetics.grant': {
    pages: ['/admin/cosmetics/paints', '/admin/cosmetics/badges', '/admin/cosmetics/owners', '/admin/users', '/admin/grants', '/admin/entitlements'],
    why: 'Granting starts from the cosmetic, from the person or in bulk, and shows who holds what.',
  },
  'cosmetics.subscriber_rewards': { pages: ['/admin/cosmetics/subscribers', '/admin/users'], why: 'The user page shows the rewards an account is due.' },
  'cosmetics.subscriber_run': { pages: ['/admin/cosmetics/subscribers', '/admin/users'], why: 'The user page shows the rewards an account is due.' },
  'offline_screens.remove': { pages: ['/admin/offline-screens', '/admin/users'], why: 'The user page has the account’s own screen.' },
  'offline_screens.restrict': { pages: ['/admin/offline-screens', '/admin/users'], why: 'The user page has the account’s own screen.' },
  'roles.manage': { pages: ['/admin/users', '/admin/roles', '/admin/grants'], why: 'Roles are given from the person or in bulk.' },
  'roles.assign': { pages: ['/admin/users', '/admin/roles', '/admin/grants'], why: 'Roles are given from the person or in bulk.' },
  'shop.manage': { pages: ['/admin/shop/items', '/admin/shop/status'], why: 'Covers the whole shop; the status page has a permission of its own too.' },
  'users.message': { pages: ['/admin/messages', '/admin/users'], why: 'The user page writes to the account in front of you.' },
  'users.messages_view': { pages: ['/admin/messages', '/admin/users'], why: 'The user page shows what that account was sent.' },
  'entitlements.view': { pages: ['/admin/users', '/admin/entitlements'], why: 'The user page has the account’s own part of the graph.' },
};

describe('permissions of the admin pages', () => {
  const all = SECTIONS.flatMap((g) => g.items);
  const known = new Set(PERMISSION_GROUPS.flatMap((g) => g.items.map((i) => i.key)));
  it('names at least one known permission on every page', () => {
    for (const s of all) {
      expect(s.any.length, `${s.href} names no permission`).toBeGreaterThan(0);
      for (const p of s.any) expect(known.has(p), `${s.href}: ${p} isn’t in the role editor`).toBe(true);
    }
  });
  it('gives every page its own: one that opens two pages is on the short list above', () => {
    const pages = new Map<string, string[]>();
    for (const s of all) for (const p of s.any) pages.set(p, [...(pages.get(p) ?? []), s.href]);
    const shared = Object.fromEntries([...pages].filter(([, on]) => on.length > 1).map(([p, on]) => [p, on.sort()]));
    expect(shared).toEqual(Object.fromEntries(Object.entries(SHARED).map(([p, s]) => [p, [...s.pages].sort()])));
    for (const s of Object.values(SHARED)) expect(s.why).toMatch(/\.$/);
  });
  it('lets each Developer apps permission into the admin pages on its own', () => {
    for (const p of sectionFor('/admin/apps')!.any) expect(isAdmin({ permissions: [p] }), p).toBe(true);
  });
});

describe('fits', () => {
  it('sticks only while the column fits under the header', () => {
    expect(fits(744, 800, 56)).toBe(true);
    expect(fits(745, 800, 56)).toBe(true); // a pixel of rounding
    expect(fits(900, 800, 56)).toBe(false);
  });
});

describe('withParam', () => {
  it('sets, replaces and removes one parameter, keeping the rest', () => {
    const u = new URL('http://x/admin/cosmetics/badges?q=star');
    expect(withParam(u, 'badge', '42')).toBe('?q=star&badge=42');
    expect(withParam(new URL('http://x/a?badge=1&q=s'), 'badge', '2')).toBe('?badge=2&q=s');
    expect(withParam(new URL('http://x/a?badge=1'), 'badge', null)).toBe('/a');
  });
});
