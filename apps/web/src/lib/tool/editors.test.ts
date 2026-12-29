import { describe, expect, it } from 'vitest';
import type { EditorPermission } from '$lib/gql/graphql';
import {
  setGroup,
  triState,
  channelAccess,
  managesChannels,
  ALL_SETS,
  EMOTE_PERMISSIONS,
  GROUPS,
  PERMISSIONS,
  allOn,
  canManage,
  covers,
  effective,
  emoteCan,
  emotePermissionsIdle,
  transferTargets,
  uploadTargets,
  grantOn,
  grantable,
  ordered,
  permissionLabels,
  permissionPhrase,
  setAccess,
  scopeInput,
  scopeLabel,
  scopeOf,
  setAll,
  STAFF_GRANTS,
  toggle,
  toggleSet,
  within,
} from './editors';

const perms = (...p: EditorPermission[]) => p;

describe('account editor permissions', () => {
  it('groups every permission once, each with a short line, a detail and an icon', () => {
    expect(GROUPS.map((g) => g.label)).toEqual(['Emote sets', 'Emotes', 'Profile', 'Channels', 'Billing and subscription', 'Editors']);
    const keys = PERMISSIONS.map((p) => p.key);
    expect(new Set(keys).size).toBe(keys.length);
    expect(keys).toHaveLength(10); // EMOTE_TRANSFER is retired
    for (const g of GROUPS) expect(g.icon).toBeTruthy();
    for (const p of PERMISSIONS) {
      expect(p.line.length).toBeLessThan(70);
      expect(p.detail.length).toBeGreaterThan(20);
      expect(p.detail.length).toBeLessThan(160);
    }
  });

  it('checks every permission now: no "saved now" notes, and the emote ones need every set', () => {
    const all = JSON.stringify(GROUPS);
    expect(all).not.toMatch(/subscriptions launch|saved now/i);
    const emotes = GROUPS.find((g) => g.label === 'Emotes')!;
    expect(emotes.needsAllSets).toBe(true);
    expect(emotes.items.map((p) => p.key)).toEqual(['EMOTE_UPLOAD', 'EMOTE_MANAGE']);
    // Billing says what the API gates: the portal needs both, starting one needs both.
    const billing = GROUPS.find((g) => g.label === 'Billing and subscription')!;
    expect(billing.items.map((p) => p.key)).toEqual(['BILLING_PAYMENT', 'BILLING_SUBSCRIPTION']);
    expect(billing.items[0].detail).toMatch(/needs Manage subscription too/);
    expect(billing.items[1].detail).toMatch(/also needs Manage payment methods/);
  });

  it('names permissions in order, channel settings on their own', () => {
    expect(ordered(['EDITORS', 'EMOTES', 'EMOTES'])).toEqual(['EMOTES', 'EDITORS']);
    expect(permissionLabels(['SETS', 'EMOTES'])).toBe('Edit set emotes and manage sets');
    expect(permissionLabels(['SETS', 'EMOTES', 'CHANNELS'])).toBe('Edit set emotes, manage sets and change channel settings');
    expect(permissionLabels(['CHANNELS'])).toBe('Change channel settings');
    expect(permissionLabels([])).toBe('Nothing');
    expect(permissionLabels(PERMISSIONS.map((p) => p.key))).toBe('Everything');
    // "Everything" means every listed permission: Sets doesn't stand in for Channel settings.
    expect(permissionLabels(PERMISSIONS.map((p) => p.key).filter((k) => k !== 'CHANNELS'))).not.toBe('Everything');
  });

  it('ticks sets without channel settings, and each comes off on its own', () => {
    expect(toggle([], 'SETS', true)).toEqual(['SETS']);
    expect(toggle(['SETS', 'CHANNELS'], 'CHANNELS', false)).toEqual(['SETS']);
    expect(toggle(['SETS', 'CHANNELS'], 'SETS', false)).toEqual(['CHANNELS']);
    expect(toggle(['CHANNELS'], 'CHANNELS', false)).toEqual([]);
    expect(toggle(['SETS'], 'CHANNELS', true)).toEqual(['SETS', 'CHANNELS']);
  });

  it('ticks everything you can grant, and nothing more', () => {
    const offer = grantable(new Set(perms('EMOTES', 'EDITORS')));
    expect(setAll(true, offer)).toEqual(['EMOTES', 'EDITORS']);
    expect(setAll(false, offer)).toEqual([]);
    expect(allOn(['EMOTES', 'EDITORS'], offer)).toBe(true);
    expect(allOn(['EMOTES'], offer)).toBe(false);
    expect(allOn([], [])).toBe(false);
    const owner = grantable(grantOn([], 'ME', 'ME'));
    expect(setAll(true, owner)).toHaveLength(10);
  });

  it('leaves the billing ones to the account’s owner, and with an editor who has them', () => {
    const staff = grantable(STAFF_GRANTS);
    expect(setAll(true, staff)).toHaveLength(8);
    expect(setAll(true, staff).some((k) => k.startsWith('BILLING_'))).toBe(false);
    expect(setAll(true, staff, ['EMOTES', 'BILLING_PAYMENT'])).toContain('BILLING_PAYMENT');
    expect(setAll(false, staff, ['EMOTES', 'BILLING_PAYMENT'])).toEqual(['BILLING_PAYMENT']);
  });

  it('gives the owner everything and an editor their grant', () => {
    const grants = [{ account: { id: 'A' }, permissions: perms('EMOTES', 'SETS') }];
    expect(grantOn(grants, 'ME', 'ME').size).toBe(10);
    expect([...grantOn(grants, 'A', 'ME')]).toEqual(['EMOTES', 'SETS']);
    expect(grantOn(grants, 'B', 'ME').size).toBe(0);
    expect(grantOn(grants, null, 'ME').size).toBe(0);
  });

  it('never offers more than you hold', () => {
    const held = new Set(perms('EMOTES', 'EDITORS'));
    expect(grantable(held).map((p) => p.key)).toEqual(['EMOTES', 'EDITORS']);
    expect(canManage(held, ['EMOTES'])).toBe(true);
    expect(canManage(held, ['EMOTES', 'SETS'])).toBe(false);
    expect(canManage(new Set(perms('EMOTES')), ['EMOTES'])).toBe(false);
  });

  it('lets a manager with Sets but not Channel settings manage an editor holding only Sets', () => {
    const held = grantOn([{ account: { id: 'A' }, permissions: perms('SETS', 'EDITORS') }], 'A', 'ME');
    expect(held.has('CHANNELS')).toBe(false);
    expect(canManage(held, ['SETS'])).toBe(true);
    expect(canManage(held, ['SETS', 'CHANNELS'])).toBe(false);
  });
});

describe('set schedules (owner decision 2026/12/22)', () => {
  it('is its own permission beside Channel settings', () => {
    const channels = GROUPS.find((g) => g.label === 'Channels')!;
    expect(channels.items.map((p) => [p.key, p.label])).toEqual([
      ['CHANNELS', 'Channel settings'],
      ['SCHEDULES', 'Set schedules'],
    ]);
    expect(channels.items[0].detail).not.toMatch(/schedule/i);
    expect(channels.items[1].detail).toMatch(/needs Create and manage sets/);
    expect(GROUPS.find((g) => g.label === 'Emote sets')!.items[1].detail).toMatch(/scheduled or seasonal/);
    expect(permissionLabels(['CHANNELS', 'SCHEDULES'])).toBe('Change channel settings and manage set schedules');
    expect(permissionLabels(['SCHEDULES'])).toBe('Manage set schedules');
    expect(toggle(['CHANNELS'], 'SCHEDULES', true)).toEqual(['CHANNELS', 'SCHEDULES']);
    expect(toggle(['CHANNELS', 'SCHEDULES'], 'CHANNELS', false)).toEqual(['SCHEDULES']);
  });

  it('gates picking, settings and schedules as the API does', () => {
    const on = (...k: EditorPermission[]) => channelAccess({ owner: false, held: new Set(k) });
    expect(channelAccess({ owner: true, held: new Set() })).toEqual({ pick: true, settings: true, schedules: true });
    expect(on('SETS')).toEqual({ pick: true, settings: false, schedules: false });
    expect(on('CHANNELS')).toEqual({ pick: true, settings: true, schedules: false });
    expect(on('SCHEDULES')).toEqual({ pick: false, settings: false, schedules: true });
    expect(on('EMOTES', 'PROFILE')).toEqual({ pick: false, settings: false, schedules: false });
    expect(channelAccess({ owner: false, held: new Set(), staff: true })).toEqual({ pick: true, settings: false, schedules: false });
    expect(managesChannels(['SCHEDULES'])).toBe(true);
    expect(managesChannels(['EMOTES', 'EDITORS'])).toBe(false);
  });

  it('a manager without it can’t grant it', () => {
    const held = grantOn([{ account: { id: 'A' }, permissions: perms('CHANNELS', 'EDITORS') }], 'A', 'ME');
    expect(grantable(held).map((p) => p.key)).not.toContain('SCHEDULES');
    expect(canManage(held, ['CHANNELS', 'SCHEDULES'])).toBe(false);
  });
});

describe('the retired transfer permission (owner decision 2026/11/22)', () => {
  it('is not in the picker, nor phrased, nor grantable, nor counted as an emote permission', () => {
    expect(PERMISSIONS.map((p) => p.key)).not.toContain('EMOTE_TRANSFER');
    expect(PERMISSIONS.some((p) => /transfer/i.test(`${p.label} ${p.line}`))).toBe(false);
    expect(grantable(new Set(['EMOTE_TRANSFER', 'EMOTE_MANAGE'] as EditorPermission[])).map((p) => p.key)).toEqual(['EMOTE_MANAGE']);
    expect(permissionPhrase(['EMOTE_TRANSFER'])).toBe('do nothing');
    expect(permissionPhrase(['EMOTE_MANAGE', 'EMOTE_TRANSFER'])).toBe('manage emotes');
    expect(EMOTE_PERMISSIONS).not.toContain('EMOTE_TRANSFER');
  });
});

describe('emote permissions on another account', () => {
  const me = { id: 'ME', displayName: 'Me' };
  const grants = [
    { account: { id: 'A', displayName: 'Zed' }, permissions: perms('EMOTE_UPLOAD', 'EMOTE_MANAGE'), allSets: true },
    { account: { id: 'B', displayName: 'Ann' }, permissions: perms('EMOTE_UPLOAD', 'EMOTE_TRANSFER', 'EMOTES'), allSets: false },
    { account: { id: 'C', displayName: 'Bo' }, permissions: perms('EMOTE_UPLOAD', 'EMOTE_TRANSFER') },
    { account: { id: 'D', displayName: 'Cy' }, permissions: perms('SETS') },
  ];

  it('drops them on a grant limited to some sets', () => {
    expect(effective(grants[1])).toEqual(['EMOTES']);
    expect(effective(grants[0])).toEqual(['EMOTE_UPLOAD', 'EMOTE_MANAGE']);
    expect(effective(grants[3])).toEqual(['SETS']);
    expect(emotePermissionsIdle(grants[1])).toBe(true);
    expect(emotePermissionsIdle(grants[0])).toBe(false);
    expect(emotePermissionsIdle({ permissions: ['EMOTES'], allSets: false })).toBe(false);
  });

  it('allows editing your own emotes and those of accounts where you manage emotes', () => {
    expect(emoteCan(grants, 'ME', 'ME', 'EMOTE_MANAGE')).toBe(true);
    expect(emoteCan(grants, 'A', 'ME', 'EMOTE_MANAGE')).toBe(true);
    expect(emoteCan(grants, 'B', 'ME', 'EMOTE_MANAGE')).toBe(false);
    expect(emoteCan(grants, 'B', 'ME', 'EMOTE_TRANSFER')).toBe(false);
    // Retired (ADR 0014, amendment 2026/11/22): a grant that still lists it lets nobody transfer.
    expect(emoteCan(grants, 'C', 'ME', 'EMOTE_TRANSFER')).toBe(false);
    expect(emoteCan(grants, 'Z', 'ME', 'EMOTE_MANAGE')).toBe(false);
    expect(emoteCan(grants, 'A', null, 'EMOTE_MANAGE')).toBe(false);
    expect(emoteCan(null, 'A', 'ME', 'EMOTE_MANAGE')).toBe(false);
  });

  it('offers yourself first for uploads, then accounts where you hold Upload on every set', () => {
    expect(uploadTargets(me, grants)).toEqual([
      { id: 'ME', displayName: 'Me', self: true },
      { id: 'C', displayName: 'Bo', self: false },
      { id: 'A', displayName: 'Zed', self: false },
    ]);
    expect(uploadTargets(me, null)).toEqual([{ id: 'ME', displayName: 'Me', self: true }]);
    expect(uploadTargets(null, grants)).toEqual([]);
  });

  it('transfers only to yourself or accounts that trust you with uploads, never the owner', () => {
    expect(transferTargets(me, grants, 'A').map((t) => t.id)).toEqual(['ME', 'C']);
    expect(transferTargets(me, grants, 'ME').map((t) => t.id)).toEqual(['C', 'A']);
  });
});

describe('sets an editor may edit', () => {
  const sets = [
    { id: 's1', name: 'Main' },
    { id: 's2', name: 'Subs' },
  ];

  it('defaults to every set, new ones included', () => {
    expect(scopeOf(null)).toEqual(ALL_SETS);
    expect(scopeOf({ allSets: true, setIds: [] })).toEqual(ALL_SETS);
    expect(scopeOf({ allSets: false, setIds: ['s1'] })).toEqual({ all: false, ids: ['s1'] });
    expect(scopeInput(ALL_SETS)).toEqual([]);
    expect(covers(ALL_SETS, 'anything')).toBe(true);
  });

  it('picks sets one by one and goes back to all when none is left', () => {
    let s = toggleSet(ALL_SETS, 's1', true);
    expect(s).toEqual({ all: false, ids: ['s1'] });
    s = toggleSet(s, 's2', true);
    expect(scopeInput(s)).toEqual(['s1', 's2']);
    expect(covers(s, 's2')).toBe(true);
    expect(covers(s, 's3')).toBe(false);
    s = toggleSet(toggleSet(s, 's1', false), 's2', false);
    expect(s).toEqual(ALL_SETS);
  });

  it('labels the choice', () => {
    expect(scopeLabel(ALL_SETS, sets)).toBe('All sets');
    expect(scopeLabel({ all: false, ids: ['s2'] }, sets)).toBe('Subs');
    expect(scopeLabel({ all: false, ids: ['s1', 's2'] }, sets)).toBe('2 sets');
  });

  it('never lets a limited manager hand out or change more sets than theirs', () => {
    const mine = { all: false as const, ids: ['s1'] };
    expect(within({ all: false, ids: ['s1'] }, mine)).toBe(true);
    expect(within(ALL_SETS, mine)).toBe(false);
    expect(within({ all: false, ids: ['s1', 's2'] }, mine)).toBe(false);
    const held = new Set(perms('EMOTES', 'EDITORS'));
    expect(canManage(held, ['EMOTES'], mine, { all: false, ids: ['s1'] })).toBe(true);
    expect(canManage(held, ['EMOTES'], mine, ALL_SETS)).toBe(false);
  });
});

describe('wording of what an editor can do', () => {
  it('reads as actions, not bare nouns', () => {
    expect(permissionLabels(['EMOTES', 'SETS', 'EDITORS'])).toBe('Edit set emotes, manage sets and manage editors');
    expect(permissionPhrase(['EMOTES', 'PROFILE'])).toBe('edit set emotes and edit the profile');
    expect(permissionPhrase([])).toBe('do nothing');
  });
});

describe('what you may do with a set', () => {
  const none = new Set<EditorPermission>();
  it('gives a stranger nothing', () => {
    expect(setAccess({ owner: false, setEditor: false, staff: false, held: none })).toEqual({ emotes: false, rename: false, manage: false });
  });
  it('gives the owner and staff everything', () => {
    expect(setAccess({ owner: true, setEditor: false, staff: false, held: none })).toEqual({ emotes: true, rename: true, manage: true });
    expect(setAccess({ owner: false, setEditor: false, staff: true, held: none })).toEqual({ emotes: true, rename: true, manage: true });
  });
  it('lets staff with only sets.edit_entries change emotes and names, not manage', () => {
    expect(setAccess({ owner: false, setEditor: false, staff: false, entries: true, held: none })).toEqual({ emotes: true, rename: true, manage: false });
  });
  it('lets a per-set editor change the emotes and name but not who sees it', () => {
    expect(setAccess({ owner: false, setEditor: true, staff: false, held: none })).toEqual({ emotes: true, rename: true, manage: false });
  });
  it('follows the account grant: Emotes edits emotes only, Sets manages', () => {
    expect(setAccess({ owner: false, setEditor: false, staff: false, held: new Set<EditorPermission>(['EMOTES']) })).toEqual({ emotes: true, rename: false, manage: false });
    expect(setAccess({ owner: false, setEditor: false, staff: false, held: new Set<EditorPermission>(['SETS']) })).toEqual({ emotes: true, rename: true, manage: true });
    expect(setAccess({ owner: false, setEditor: false, staff: false, held: new Set<EditorPermission>(['PROFILE', 'CHANNELS']) }).emotes).toBe(false);
  });
});

describe('what a grant really allows', () => {
  it('leaves the emote permissions out of the sentence on a set-limited grant', async () => {
    const { effectivePhrase, effectiveLabels } = await import('./editors');
    const limited = { permissions: ['EMOTE_UPLOAD', 'EMOTE_TRANSFER', 'EMOTES'] as EditorPermission[], allSets: false };
    expect(effectivePhrase(limited)).toBe('edit set emotes');
    expect(effectiveLabels(limited)).toBe('Edit set emotes');
    expect(effectivePhrase({ ...limited, allSets: true })).toContain('upload emotes');
    expect(effectivePhrase({ permissions: ['EMOTE_UPLOAD'], allSets: false })).toBe('do nothing');
  });
});

describe('the dialog tri-state tickboxes', () => {
  const emotes = GROUPS.find((g) => g.label === 'Emotes')!;
  it('reads all, some or none of what you may grant', () => {
    expect(triState([], emotes.items)).toBe('none');
    expect(triState(['EMOTE_UPLOAD'], emotes.items)).toBe('some');
    expect(triState(['EMOTE_UPLOAD', 'EMOTE_MANAGE', 'EMOTES'], emotes.items)).toBe('all');
  });
  it('a heading ticks and unticks only its group, and only what you hold', () => {
    const held = new Set<EditorPermission>(['EMOTES', 'EMOTE_UPLOAD']);
    expect(setGroup(['EMOTES'], emotes, held, true)).toEqual(['EMOTES', 'EMOTE_UPLOAD']);
    expect(setGroup(['EMOTES', 'EMOTE_UPLOAD', 'EMOTE_MANAGE'], emotes, held, false)).toEqual(['EMOTES', 'EMOTE_MANAGE']);
  });
});
