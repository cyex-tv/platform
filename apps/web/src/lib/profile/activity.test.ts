import { describe, expect, it } from 'vitest';
import { filterOf, relative, toItem } from './activity';
import { askedTab, canonicalProfile, tabOfPath, holdsDefaultTab, holdsTabStrip, editorsAccess, manageEditorsHref, profileRail, profileTabs, railKeyForPath, stripExtra, stripTabs, sectionFrom, sectionHref, sectionsFor, NOBODY, RAIL_SECTIONS, type Relation } from './rows';

const now = Date.UTC(2026, 10, 17, 12, 0, 0);
const ago = (s: number) => new Date(now - s * 1000).toISOString();

describe('relative', () => {
  it('reads like a sentence', () => {
    expect(relative(ago(10), now)).toBe('just now');
    expect(relative(ago(60), now)).toBe('a minute ago');
    expect(relative(ago(5 * 60), now)).toBe('5 minutes ago');
    expect(relative(ago(3600), now)).toBe('an hour ago');
    expect(relative(ago(3 * 86400), now)).toBe('3 days ago');
    expect(relative(ago(32 * 86400), now)).toBe('a month ago');
    expect(relative(ago(70 * 86400), now)).toBe('2 months ago');
    expect(relative('nope', now)).toBe('');
  });
});

const mine: Relation = { mine: true, perms: new Set(['EMOTES', 'SETS', 'EDITORS', 'PROFILE']) };
const editor: Relation = { mine: false, perms: new Set(['EMOTES']) };
const profiler: Relation = { mine: false, perms: new Set(['PROFILE']) };

describe('toItem', () => {
  const base = { id: 'a1', actor: { id: 'u', displayName: 'U', avatar: null }, set: { id: 's', name: 'Main' }, emote: null,
    fromName: null, toName: null, badge: null, paint: null, createdAt: '2026-11-17T12:00:00Z' };
  it('maps the API kinds', () => {
    expect(toItem({ ...base, kind: 'SET_EMOTE_ADDED' })?.kind).toBe('added');
    expect(toItem({ ...base, kind: 'COSMETICS_SELECTED' })?.kind).toBe('cosmetics');
    expect(toItem({ ...base, kind: 'SET_RENAMED', fromName: 'a', toName: 'b' })).toMatchObject({ kind: 'setRenamed', from: 'a', to: 'b' });
  });
  it('drops kinds it doesn’t know', () => {
    expect(toItem({ ...base, kind: 'SOMETHING_NEW' as never })).toBeNull();
  });
});

describe('editor lines and the filter', () => {
  const base = { id: 'a1', actor: { id: 'u', displayName: 'U', avatar: null }, set: null, emote: null,
    fromName: null, toName: null, badge: null, paint: null, createdAt: '2026-11-17T12:00:00Z' };
  it('maps editor lines with the editor, names only', () => {
    const ed = { id: 'e', displayName: 'Ed', avatar: null };
    expect(toItem({ ...base, kind: 'EDITOR_ADDED', editor: ed })).toMatchObject({ kind: 'editorAdded', editor: ed });
    expect(toItem({ ...base, kind: 'EDITOR_REMOVED', editor: ed })?.kind).toBe('editorRemoved');
    expect(toItem({ ...base, kind: 'SET_CREATED' })?.editor).toBeNull();
  });
  it('asks for every group (editors too) unless one is picked', () => {
    expect(filterOf({})).toEqual({ groups: ['EMOTES', 'SETS', 'COSMETICS', 'EDITORS'], actorId: null, since: null, until: null });
    expect(filterOf({ group: 'cosmetics', actor: 'x', since: 'a', until: 'b' })).toEqual({ groups: ['COSMETICS'], actorId: 'x', since: 'a', until: 'b' });
  });
});

describe('profile rows', () => {
  it('gives the public the uploads, the listed sets, the cosmetics and the activity', () => {
    expect(sectionsFor(NOBODY, false)).toEqual(['active', 'cosmetics', 'uploads', 'standing', 'sets']);
    expect(sectionsFor(NOBODY, true)).toEqual(['active', 'cosmetics', 'uploads', 'standing', 'sets', 'activity']);
  });
  it('has no Collection any more, for anyone', () => {
    for (const r of [NOBODY, editor, profiler, mine]) expect(sectionsFor(r, true)).not.toContain('collection');
    expect(profileRail('a1', 'uploads', true).flatMap((g) => g.items).some((r) => r.label === 'Collection')).toBe(false);
  });
  it('lets the owner open every section, activity only when the API has it', () => {
    expect(sectionsFor(mine, false)).toEqual(['overview', 'active', 'cosmetics', 'uploads', 'standing', 'sets', 'notifications']);
    expect(sectionsFor(mine, true)).toContain('activity');
  });
  it('gives the owner alone Overview (private, never in the rail), and nobody Favourites', () => {
    for (const r of [NOBODY, editor, profiler]) expect(sectionsFor(r, true)).not.toContain('overview');
    for (const r of [NOBODY, editor, profiler, mine]) expect(sectionsFor(r, true)).not.toContain('favourites');
    expect(sectionHref('a1', 'overview')).toBe('/users/a1/overview');
    expect(railKeyForPath('/me/favourites')).toBeNull();
  });
  it('the rail is the same public rows for every viewer: active emotes, cosmetics, uploads, standing, sets, activity', () => {
    const rows = profileRail('a1', null, true).flatMap((g) => g.items);
    expect(rows.map((r) => r.label)).toEqual(['Active', 'Cosmetics', 'Uploads', 'Standing', 'Sets', 'Activity']);
    expect(rows.map((r) => r.href)).toEqual(['/users/a1/active', '/users/a1/cosmetics', '/users/a1/uploads', '/users/a1/standing', '/users/a1/sets', '/users/a1/activity']);
    expect(RAIL_SECTIONS.every((k) => sectionsFor(NOBODY, true).includes(k))).toBe(true);
    // Nothing that only the owner may open: no /me page, no Overview, Active emotes or Channels.
    expect(rows.some((r) => r.href.startsWith('/me'))).toBe(false);
    expect(profileRail('a1', null, false).flatMap((g) => g.items).map((r) => r.label)).toEqual(['Active', 'Cosmetics', 'Uploads', 'Standing', 'Sets']);
  });
  it('gives every tab its own address, Uploaded emotes included', () => {
    expect(sectionHref('a1', 'uploads')).toBe('/users/a1/uploads');
    expect(sectionHref('a1', 'sets')).toBe('/users/a1/sets');
  });
  it('opens the first tab the viewer has when the address names none: Overview for the owner and staff, else Active emotes', () => {
    const none = null;
    expect(sectionFrom(none, sectionsFor(NOBODY, true))).toBe('active');
    expect(sectionFrom(none, sectionsFor(editor, true))).toBe('active');
    expect(sectionFrom(none, sectionsFor(mine, true))).toBe('overview');
    // Exactly one tab is current on the default page, for each viewer.
    for (const r of [NOBODY, editor, mine]) {
      const section = sectionFrom(none, sectionsFor(r, true));
      expect(profileTabs('a1', r, section, '/users/a1', true).filter((t) => t.current)).toHaveLength(1);
    }
  });
  it('holds a bare address until the session is known, never one that names a tab', () => {
    expect(holdsDefaultTab(null, false)).toBe(true);
    expect(holdsDefaultTab(null, true)).toBe(false);
    expect(holdsDefaultTab('sets', false)).toBe(false);
  });
  it('holds the tab strip until the session answers, whatever tab is open', () => {
    expect(holdsTabStrip(false)).toBe(true);
    expect(holdsTabStrip(true)).toBe(false);
  });
  it('falls back to the first tab for sections the viewer lacks', () => {
    expect(sectionFrom('overview', sectionsFor(NOBODY, true))).toBe('active');
    expect(sectionFrom('sets', sectionsFor(mine, false))).toBe('sets');
    expect(sectionFrom('cosmetics', sectionsFor(NOBODY, false))).toBe('cosmetics');
  });
  it('puts the /me pages under their row', () => {
    expect(railKeyForPath('/me/sets/x')).toBe('sets');
    expect(railKeyForPath('/me/emotes/x')).toBe('uploads');
    expect(railKeyForPath('/me/upload')).toBe('uploads');
    expect(railKeyForPath('/me/cosmetics')).toBe('cosmetics');
    expect(railKeyForPath('/me/settings/account')).toBeNull();
    // Editors is Settings → Editors now (the old /me/editors redirects there).
    expect(railKeyForPath('/me/editors')).toBeNull();
  });
  it('marks one current row; an owner-only section marks none', () => {
    const rows = profileRail('a1', 'sets', false).flatMap((g) => g.items);
    expect(rows.filter((r) => r.current).map((r) => r.label)).toEqual(['Sets']);
    expect(profileRail('a1', 'overview', true).flatMap((g) => g.items).some((r) => r.current)).toBe(false);
  });
});

describe('the phone strip on pages without a rail row', () => {
  it('names Upload, Notifications and the owner-only sections', () => {
    expect(stripExtra('/me/upload')?.label).toBe('Upload');
    // Notifications is a profile tab now (/me/notifications redirects there).
    expect(stripExtra('/me/notifications')).toBeNull();
    // Account and Editors are Settings tabs (their old /me addresses redirect).
    expect(stripExtra('/me/account')).toBeNull();
    expect(stripExtra('/me/editors')).toBeNull();
    // Manage editors has no tab: the strip names it while you are on it.
    expect(stripExtra('/users/a1/editors', 'editors')).toMatchObject({ label: 'Editors', href: '/users/a1/editors', current: true });
    // /me/channels redirects to the Channel dashboard's pop-up (owner, 2026/12/22).
    expect(stripExtra('/me/channels')).toBeNull();
    expect(stripExtra('/me/favourites')).toBeNull();
    expect(stripExtra('/users/a1', 'overview')).toMatchObject({ label: 'Overview', href: '/users/a1/overview', current: true });
    expect(stripExtra('/users/a1', 'active')).toBeNull();
    expect(stripExtra('/users/a1', 'sets')).toBeNull();
    expect(stripExtra('/me/sets')).toBeNull();
    expect(stripExtra('/me/uploads-old')).toBeNull();
    expect(stripExtra('/users/x')).toBeNull();
  });
  it('marks the extra tab and no other', () => {
    const groups = profileRail('a', 'uploads', false);
    expect(stripTabs(groups, stripExtra('/me/upload')).filter((t) => t.current).map((t) => t.label)).toEqual(['Upload']);
    expect(stripTabs(groups, null).filter((t) => t.current).map((t) => t.label)).toEqual(['Uploads']);
  });
});

describe('the owner-only Notifications tab', () => {
  const visitors: Relation[] = [NOBODY, editor, profiler, { mine: false, perms: new Set(['EDITORS', 'EMOTES', 'SETS', 'PROFILE', 'CHANNELS']) }];
  it('opens Notifications for the owner only', () => {
    expect(sectionsFor(mine, true)).toContain('notifications');
    expect(sectionFrom('notifications', sectionsFor(mine, true))).toBe('notifications');
    for (const r of visitors) {
      expect(sectionsFor(r, true)).not.toContain('notifications');
      expect(sectionFrom('notifications', sectionsFor(r, true))).toBe('active');
      // The old Account tab is not a profile section any more (its address redirects to Settings).
      expect(sectionFrom('account', sectionsFor(r, true))).toBe('active');
    }
    expect(sectionFrom('account', sectionsFor(mine, true))).toBe('overview');
  });
  it('gives nobody an Editors tab (it is Settings → Editors, and Manage editors for the others)', () => {
    const own = profileTabs('a1', mine, 'uploads', '/users/a1', true);
    expect(own.map((t) => t.label)).toEqual(['Overview', 'Active', 'Cosmetics', 'Uploads', 'Standing', 'Sets', 'Activity']);
    expect(own.find((t) => t.label === 'Notifications')).toBeUndefined();
    expect(own.find((t) => t.label === 'Account')).toBeUndefined();
    const pub = profileTabs('a1', NOBODY, 'uploads', '/users/a1', true);
    expect(pub.map((t) => t.label)).toEqual(['Active', 'Cosmetics', 'Uploads', 'Standing', 'Sets', 'Activity']);
    // The public rows are the same for every viewer.
    for (const r of visitors) expect(profileTabs('a1', r, 'uploads', '/users/a1', true)).toEqual(pub);
  });
  it('marks exactly one tab current', () => {
    const cur = (s: Parameters<typeof profileTabs>[2]) => profileTabs('a1', mine, s, '/users/a1', true).filter((t) => t.current).map((t) => t.label);
    expect(cur('notifications')).toEqual(['Notifications']);
    // Notifications and Manage editors have no tab of their own; each appears (current) only while you are on it.
    expect(profileTabs('a1', mine, 'notifications', '/users/a1', true).map((t) => t.label)).toContain('Notifications');
    expect(profileTabs('a1', editor, 'editors', '/users/a1/editors', true).filter((t) => t.current).map((t) => t.label)).toEqual(['Editors']);
    expect(cur('overview')).toEqual(['Overview']);
    expect(cur('sets')).toEqual(['Sets']);
    // Overview leads the owner's row on every section, not only when opened from the account menu.
    for (const k of ['uploads', 'sets', 'cosmetics', 'activity', 'overview', 'notifications'] as const)
      expect(profileTabs('a1', mine, k, '/users/a1', true)[0]).toMatchObject({ label: 'Overview', href: '/users/a1/overview', icon: 'gauge' });
  });
});

describe('Manage editors (/users/<id>/editors)', () => {
  const granted: Relation = { mine: false, perms: new Set(['EDITORS', 'SETS']) };
  const viewer: Relation = { mine: false, perms: new Set(), staff: { view: true, editors: false } };
  const manager: Relation = { mine: false, perms: new Set(), staff: { view: false, editors: true } };
  it('opens by address for everyone; the page decides what it shows', () => {
    for (const r of [NOBODY, editor, profiler, granted, viewer, manager, mine]) {
      expect(sectionsFor(r, true)).not.toContain('editors');
      expect(sectionFrom('editors', sectionsFor(r, true))).toBe('editors');
    }
  });
  it('lets the owner, editors holding EDITORS and staff manage, staff with view_private read, and nobody else in', () => {
    expect(editorsAccess(mine)).toBe('owner');
    expect(editorsAccess(granted)).toBe('grant');
    expect(editorsAccess(manager)).toBe('staff');
    expect(editorsAccess({ ...manager, perms: new Set(['EDITORS']) })).toBe('grant');
    expect(editorsAccess(viewer)).toBe('view');
    for (const r of [NOBODY, editor, profiler]) expect(editorsAccess(r)).toBe('none');
  });
  it('shows the Manage editors button to those who manage: Settings for the owner, the page for the others', () => {
    expect(manageEditorsHref('a1', mine)).toBe('/me/settings/editors');
    expect(manageEditorsHref('a1', granted)).toBe('/users/a1/editors');
    expect(manageEditorsHref('a1', manager)).toBe('/users/a1/editors');
    for (const r of [NOBODY, editor, profiler, viewer]) expect(manageEditorsHref('a1', r)).toBeNull();
  });
});

describe('staff on someone else\'s profile', () => {
  const viewer: Relation = { mine: false, perms: new Set(), staff: { view: true, editors: false } };
  const manager: Relation = { mine: false, perms: new Set(), staff: { view: true, editors: true } };
  const managerOnly: Relation = { mine: false, perms: new Set(), staff: { view: false, editors: true } };
  const labels = (r: Relation) => profileTabs('a1', r, 'uploads', '/users/a1', true).map((t) => t.label);

  it('opens Overview with accounts.view_private; Editors is no tab for anyone (Manage editors is reached from the About panel)', () => {
    expect(sectionsFor(viewer, true)).toEqual(['overview', 'active', 'cosmetics', 'uploads', 'standing', 'sets', 'activity']);
    expect(sectionsFor(manager, true)).toEqual(sectionsFor(viewer, true));
    expect(sectionsFor(managerOnly, true)).toEqual(['active', 'cosmetics', 'uploads', 'standing', 'sets', 'activity']);
    // Never the owner's Notifications.
    expect(sectionsFor(manager, true)).not.toContain('notifications');
    expect(sectionsFor(manager, true)).not.toContain('notifications');
  });
  it('shows the tabs in the owner order, and the public view is unchanged', () => {
    expect(labels(viewer)).toEqual(['Overview', 'Active', 'Cosmetics', 'Uploads', 'Standing', 'Sets', 'Activity']);
    expect(labels(managerOnly)).toEqual(['Active', 'Cosmetics', 'Uploads', 'Standing', 'Sets', 'Activity']);
    expect(labels(NOBODY)).toEqual(['Active', 'Cosmetics', 'Uploads', 'Standing', 'Sets', 'Activity']);
    expect(labels({ ...viewer, staff: { view: true, editors: false, karma: true } })).toEqual(labels(viewer));
  });
  it('asked by address, staff without the permission fall back to the first tab', () => {
    expect(sectionFrom('overview', sectionsFor(managerOnly, true))).toBe('active');
  });
  it('is not applied on your own account', () => {
    expect(sectionsFor({ ...mine, staff: { view: true, editors: true } }, true)).toEqual(sectionsFor(mine, true));
  });
});

describe('the Upload standing tab', () => {
  const viewer: Relation = { mine: false, perms: new Set(), staff: { view: true, editors: false } };
  const reader: Relation = { mine: false, perms: new Set(), staff: { view: false, editors: false, karma: true } };
  const editorsOnly: Relation = { mine: false, perms: new Set(), staff: { view: false, editors: true } };
  it('is on every profile, for everyone (public, ADR 0041 amendment 2), after Uploaded emotes', () => {
    for (const r of [mine, viewer, reader, NOBODY, editor, profiler, editorsOnly]) {
      const keys = sectionsFor(r, true);
      expect(keys.indexOf('standing')).toBe(keys.indexOf('uploads') + 1);
    }
  });
  it('sits right after Uploaded emotes in the tab row', () => {
    const labels = profileTabs('a1', mine, 'standing', '/users/a1', true).map((t) => t.label);
    expect(labels.indexOf('Standing')).toBe(labels.indexOf('Uploads') + 1);
    expect(profileTabs('a1', mine, 'standing', '/users/a1', true).filter((t) => t.current).map((t) => t.label)).toEqual(['Standing']);
    expect(profileTabs('a1', NOBODY, 'uploads', '/users/a1', true).some((t) => t.label === 'Standing')).toBe(true);
  });
});

describe('profile tab addresses', () => {
  const to = (u: string) => canonicalProfile(new URL(`http://x${u}`));
  it('reads the tab from the path, and only a tab the profile has', () => {
    expect(tabOfPath('/users/a1/sets')).toBe('sets');
    expect(tabOfPath('/users/a1')).toBeNull();
    expect(askedTab('/users/a1/sets')).toBe('sets');
    expect(askedTab('/users/a1/nope')).toBeNull();
  });
  it('leaves a right address alone', () => {
    expect(to('/users/a1')).toBeNull();
    expect(to('/users/a1/sets?page=2')).toBeNull();
  });
  it('turns ?s=<tab> into the path and keeps every other parameter', () => {
    expect(to('/users/a1?s=sets')).toBe('/users/a1/sets');
    expect(to('/users/a1?page=2&s=activity&from=2026-11-01')).toBe('/users/a1/activity?page=2&from=2026-11-01');
    expect(to('/users/a%201?s=collection')).toBe('/users/a%201/cosmetics');
    expect(to('/users/a1?s=avatar')).toBe('/me/settings/picture');
    // The old Account tab is Settings → Account now.
    expect(to('/users/a1/account')).toBe('/me/settings/account');
    expect(to('/users/a1/account?x=1')).toBe('/me/settings/account');
    expect(to('/users/a1?s=account')).toBe('/me/settings/account');
  });
  it('sends an unknown tab to the default, in the path or in ?s=', () => {
    expect(to('/users/a1/nope')).toBe('/users/a1');
    expect(to('/users/a1/nope?c=kick')).toBe('/users/a1?c=kick');
    expect(to('/users/a1?s=nope')).toBe('/users/a1');
  });
  it('lets the path win over a leftover ?s=', () => {
    expect(to('/users/a1/sets?s=uploads')).toBe('/users/a1/sets');
  });
});
