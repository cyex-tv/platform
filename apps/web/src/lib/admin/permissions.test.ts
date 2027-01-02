import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';
import { CODE_PERMISSIONS, EVENT_PERMISSIONS, groupState, groupsFor, ITEM_PERMISSIONS, PERMISSION_GROUPS, permissionInfo, permissionLabel, toggleGroup, USER_PAGE_PERMISSIONS } from './permissions';

// The API's permission names, read from its source so a new one can't go unlabelled.
const rust = readFileSync(new URL('../../../../../crates/shared/src/permissions.rs', import.meta.url), 'utf8');
const API = [...rust.matchAll(/pub const [A-Z_]+: &str = "([a-z_.]+)";/g)].map((m) => m[1]);

describe('permission labels', () => {
  it('names every permission the API has, once, in one group', () => {
    expect(API.length).toBeGreaterThan(20);
    const keys = PERMISSION_GROUPS.flatMap((g) => g.items.map((i) => i.key));
    expect(new Set(keys).size).toBe(keys.length);
    expect([...keys].sort()).toEqual([...API].sort());
  });

  it('gives each a short label and a sentence for the tooltip', () => {
    for (const g of PERMISSION_GROUPS)
      for (const i of g.items) {
        expect(i.label.length, i.key).toBeLessThanOrEqual(28);
        expect(i.label).not.toContain('.');
        expect(i.hint, i.key).toMatch(/^[A-Z].*\.$/);
        expect(i.hint).not.toBe(i.label);
      }
  });

  it('makes unknown names readable instead of failing', () => {
    expect(permissionLabel('emotes.review')).toBe('Review uploads');
    expect(permissionInfo('payouts.send_money')).toEqual({ key: 'payouts.send_money', label: 'Send money', hint: 'payouts.send_money' });
    expect(permissionLabel('weird')).toBe('Weird');
  });

  it('groups what the API lists, unknown names last', () => {
    const groups = groupsFor(['audit.view', 'emotes.review', 'later.thing']);
    expect(groups.map((g) => g.label)).toEqual(['Emotes', 'System', 'Other']);
    expect(groups[2].items[0].label).toBe('Thing');
  });
});

describe('finer permissions', () => {
  const idx = (k: string) => {
    const g = PERMISSION_GROUPS.find((x) => x.items.some((i) => i.key === k))!;
    return { g: g.id, n: g.items.findIndex((i) => i.key === k) };
  };

  it('sit in the broad permission’s group, after it', () => {
    const finer: Record<string, string[]> = {
      'codes.manage': ['codes.view', 'codes.create', 'codes.disable', 'codes.reveal', 'codes.delete'],
      'shop.manage': ['shop.items_view', 'shop.items_edit', 'shop.items_delete', 'shop.items_arrange', 'shop.status'],
      'cosmetics.manage': ['cosmetics.badges', 'cosmetics.paints', 'cosmetics.delete'],
      'campaigns.manage': ['campaigns.view', 'campaigns.edit', 'campaigns.delete'],
      'users.api_tokens': ['users.api_tokens_view', 'users.api_tokens_create', 'users.api_tokens_revoke'],
      'stats.view': ['stats.money'],
      'users.notes': ['users.notes_view', 'users.notes_add', 'users.notes_delete'],
      'events.manage': ['events.view', 'events.edit', 'events.delete', 'events.gift_goals'],
      'sets.edit_any': ['sets.view_hidden', 'sets.edit_entries', 'sets.visibility', 'sets.capacity', 'sets.delete', 'sets.personal'],
      'roles.manage': ['roles.limits'],
    };
    for (const [broad, list] of Object.entries(finer))
      for (const k of list) {
        expect(idx(k).g, k).toBe(idx(broad).g);
        expect(idx(k).n, k).toBeGreaterThan(idx(broad).n);
      }
  });

  it('opens the admin user pages for each note permission', () => {
    for (const k of ['users.notes_view', 'users.notes_add', 'users.notes_delete']) expect(USER_PAGE_PERMISSIONS).toContain(k);
  });

  it('keeps sending, viewing and withdrawing messages apart, in one group', () => {
    const [send, view, withdraw] = ['users.message', 'users.messages_view', 'users.messages_withdraw'].map(idx);
    expect(new Set([send.g, view.g, withdraw.g]).size).toBe(1);
    expect(new Set([send.n, view.n, withdraw.n]).size).toBe(3);
    // Withdrawing is done in the list, so on its own it opens no user page.
    expect(USER_PAGE_PERMISSIONS).toContain('users.message');
    expect(USER_PAGE_PERMISSIONS).toContain('users.messages_view');
    expect(USER_PAGE_PERMISSIONS).not.toContain('users.messages_withdraw');
  });

  it('lists each area’s broad and finer names for its page', () => {
    expect(CODE_PERMISSIONS).toEqual(['codes.manage', 'codes.view', 'codes.create', 'codes.disable', 'codes.reveal', 'codes.delete']);
    expect(ITEM_PERMISSIONS).toEqual(['shop.manage', 'shop.items_view', 'shop.items_edit', 'shop.items_delete', 'shop.items_arrange']);
    expect(EVENT_PERMISSIONS).toContain('events.gift_goals');
  });
});

describe('group checkbox', () => {
  const mod = PERMISSION_GROUPS.find((g) => g.id === 'moderation')!;
  const keys = mod.items.map((i) => i.key);
  const all = () => true;

  it('is empty, partial (indeterminate) or full', () => {
    expect(groupState(mod, [])).toBe('none');
    expect(groupState(mod, ['users.block', 'emotes.review'])).toBe('some');
    expect(groupState(mod, keys)).toBe('all');
  });

  it('picks the whole group, then clears it', () => {
    const on = toggleGroup(mod, ['emotes.review', 'users.block'], all);
    expect(groupState(mod, on)).toBe('all');
    expect(on).toContain('emotes.review');
    // In the editor's order: group by group.
    expect(on[0]).toBe('emotes.review');
    const off = toggleGroup(mod, on, all);
    expect(off).toEqual(['emotes.review']);
  });

  it('leaves what you may not grant or take away alone', () => {
    const mayChange = (k: string) => k !== 'users.restrict';
    // You lack users.restrict: picking the group picks the rest, and stays partial.
    const on = toggleGroup(mod, [], mayChange);
    expect(on).not.toContain('users.restrict');
    expect(groupState(mod, on)).toBe('some');
    // Clicking again clears what you may change, not what someone above you set.
    const off = toggleGroup(mod, [...on, 'users.restrict'], mayChange);
    expect(off).toEqual(['users.restrict']);
  });
});
