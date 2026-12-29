// The profile's sections and its rail. The rail is public: every viewer (signed out, an editor,
// the owner) gets the same rows, and each opens something anyone may see (owner rule, 2026/11/20):
//   Active emotes (what each channel shows in chat now; owner rule 2026/12/02: the first tab, and
//   where search lands), Cosmetics (what the account shows in chat), Uploaded emotes, Upload
//   standing, Emote sets (the listed ones, ADR 0017) and Activity (public, ADR 0016, when the API
//   has it), in that order.
// Sections that are not for everyone stay openable by address but live off the rail:
//   - Overview (/overview), the owner's dashboard: the account menu opens it, and it is the
//     owner's first tab. It links on to Active emotes and Channels.
//   - Editors (/editors), owner rule 2026/12/22: your own editors are Settings → Editors
//     (/me/settings/editors, also /settings/editors) again, and /users/<id>/editors is the page for
//     managing someone else's: their editors holding the Editors permission and staff reach it from
//     the Manage editors button under the About panel's Editors (or the address); anyone else gets
//     a missing-permissions banner and nothing more (editorsAccess). It has no tab; the strip shows
//     it as an extra tab while you are on it.
//   - Account (display name, connections, sign out everywhere, your data, deleting the account) is
//     Settings → Account (owner rule 2026/12/15: it is back in Settings, not a tab on the profile).
//     The old /users/<id>/account and ?s=account addresses open it.
//   - Profile picture is not a tab here: it is Settings → Profile picture (owner rule 2026/12/04),
//     so nothing about it is on the profile page. The old ?s=avatar address opens that page.
//   - Notifications (/notifications: the filters, the list and the picked one in the panel),
//     owner rule 2026/11/22: it was /me/notifications (which now opens this tab). The first of
//     the owner-only tabs; private like the others.
// What a section shows can still depend on who looks (the owner's Uploaded emotes lists pending
// ones, the owner's Cosmetics tab is the picker), but the rows never do.
// Sections are paths under /users/<id> (/users/<id>/sets). With no tab in the address the page opens the first
// tab the viewer has (Overview for the owner and staff, else Active emotes), so exactly one tab is current.
// The old ?s=sets addresses redirect to the path form (canonicalProfile).
// The /me management pages keep their routes and mark the row they belong to. Pure, so it is tested.
import type { EditorPermission } from '$lib/gql/graphql';
import type { RailGroup, RailItem } from '$lib/shell/rail';

export const SECTIONS = ['overview', 'uploads', 'standing', 'active', 'sets', 'cosmetics', 'activity', 'notifications', 'editors'] as const;
export type SectionKey = (typeof SECTIONS)[number];
/** The owner's own tabs, after the public ones (never shown to anyone else). */
export const OWNER_SECTIONS = ['notifications'] as const satisfies readonly SectionKey[];
/** The sections in the rail, for everyone. */
export const RAIL_SECTIONS = ['active', 'cosmetics', 'uploads', 'standing', 'sets', 'activity'] as const satisfies readonly SectionKey[];
/** A profile section, or a /me page that sits in the profile's rail. */
export type RailKey = SectionKey | 'channels' | null;

/** What the viewer may do on the account: everything when it is theirs. */
export type Relation = {
  mine: boolean;
  perms: ReadonlySet<EditorPermission>;
  /**
   * Staff looking at someone else's account: `view` (accounts.view_private) opens that account's Overview and
   * Editors; `editors` (editors.manage_any) lets them change its editors; `karma` (users.karma) opens its
   * Upload standing. Never set on your own account.
   */
  staff?: { view: boolean; editors: boolean; karma?: boolean };
};

export const NOBODY: Relation = { mine: false, perms: new Set() };

/** Whether the viewer manages the account at all (owner or any editor permission). */
export const manages = (r: Relation) => r.mine || r.perms.size > 0;
/** Staff who may see this (someone else's) account's Overview. */
export const staffView = (r: Relation) => !r.mine && !!r.staff?.view;
/** Staff who may read this (someone else's) account's upload standing (users.karma). */
export const staffKarma = (r: Relation) => !r.mine && !!r.staff?.karma;
/** Staff who may open this (someone else's) account's Editors: to read them, or with `editors` to change them. */
export const staffEditors = (r: Relation) => !r.mine && !!(r.staff?.view || r.staff?.editors);

/**
 * What /users/<id>/editors is for this viewer: the owner's own editors live in Settings (`owner`, sent
 * there); an editor holding EDITORS manages them within their own permissions and sets (`grant`); staff
 * with editors.manage_any manage them on the owner's behalf (`staff`); staff with only
 * accounts.view_private read them (`view`); everyone else, signed out included, gets nothing (`none`).
 */
export type EditorsAccess = 'owner' | 'grant' | 'staff' | 'view' | 'none';
export function editorsAccess(r: Relation): EditorsAccess {
  if (r.mine) return 'owner';
  if (r.perms.has('EDITORS')) return 'grant';
  if (r.staff?.editors) return 'staff';
  if (r.staff?.view) return 'view';
  return 'none';
}

/** Where the About panel's Manage editors button goes: Settings → Editors for the owner, the account's editors page for a manager, none for anyone else. */
export const SETTINGS_EDITORS = '/me/settings/editors';
export function manageEditorsHref(accountId: string, r: Relation): string | null {
  const a = editorsAccess(r);
  if (a === 'owner') return SETTINGS_EDITORS;
  return a === 'grant' || a === 'staff' ? sectionHref(accountId, 'editors') : null;
}
export const canProfile = (r: Relation) => r.mine || r.perms.has('PROFILE');
export const canEditors = (r: Relation) => r.mine || r.perms.has('EDITORS');
export const canSets = (r: Relation) => r.mine || r.perms.has('SETS');

/** `/users/<id>/<key>`: every tab has its own address (a bare `/users/<id>` opens the first tab, whichever that is for the viewer). */
export function sectionHref(accountId: string, key: SectionKey): string {
  return `/users/${encodeURIComponent(accountId)}/${key}`;
}

const decode = (v: string) => {
  try {
    return decodeURIComponent(v);
  } catch {
    return v;
  }
};
const isSection = (k: string | null | undefined): k is SectionKey => !!k && (SECTIONS as readonly string[]).includes(k);

/** The tab segment of a profile path (`/users/<id>/sets` is `sets`), or null for the bare profile address. */
export function tabOfPath(pathname: string): string | null {
  const m = /^\/users\/[^/]+\/([^/]+)\/?$/.exec(pathname);
  return m ? decode(m[1]) : null;
}

/** The profile tab the address names, if it is one the profile has; null for the bare address or an unknown tab. */
export const askedTab = (pathname: string): SectionKey | null => {
  const t = tabOfPath(pathname);
  return isSection(t) ? t : null;
};

/**
 * Where a profile address should be instead, or null when it is already right: the old
 * `?s=<tab>` form becomes `/users/<id>/<tab>` (other parameters kept as written; the browser keeps
 * the #hash), the removed Collection tab opens Cosmetics, the removed Profile picture tab opens
 * Settings, the old Account tab opens Settings → Account, and a tab the profile doesn't have falls back to the bare address.
 */
export function canonicalProfile(url: URL): string | null {
  const m = /^(\/users\/[^/]+)(?:\/([^/]+))?\/?$/.exec(url.pathname);
  if (!m) return null;
  const [, base, seg] = m;
  const parts = url.search.replace(/^\?/, '').split('&').filter(Boolean);
  const old = parts.find((p) => p === 's' || p.startsWith('s='));
  const rest = parts.filter((p) => p !== old);
  const legacy = old === undefined ? null : decode(old.slice(2).replace(/\+/g, ' '));
  if (!seg && legacy === 'avatar') return '/me/settings/picture';
  if ((seg !== undefined ? decode(seg) : legacy) === 'account') return '/me/settings/account';
  let tab: string | null = seg === undefined ? null : decode(seg);
  if (tab === null && legacy) tab = legacy === 'collection' ? 'cosmetics' : legacy;
  const target = `${base}${isSection(tab) ? `/${tab}` : ''}${rest.length ? `?${rest.join('&')}` : ''}`;
  return target === `${url.pathname}${url.search}` ? null : target;
}

/** The sections this viewer may open on this account (the rail lists the public ones only). */
export function sectionsFor(r: Relation, activity: boolean): SectionKey[] {
  const out: SectionKey[] = [];
  if (r.mine || staffView(r)) out.push('overview');
  out.push('active');
  out.push('cosmetics');
  out.push('uploads');
  // Upload standing is public (ADR 0041, amendment 2): every profile has it.
  out.push('standing');
  out.push('sets');
  if (r.mine) out.push(...OWNER_SECTIONS);
  if (activity) out.push('activity');
  return out;
}

/** Sections no tab leads to that open for everyone by address and decide themselves what to show (Editors: editorsAccess). */
export const ADDRESS_ONLY: readonly SectionKey[] = ['editors'];

/** The section the address asks for, if the viewer has it (or it is ADDRESS_ONLY); otherwise the first tab they have (Overview, else Active emotes). */
export function sectionFrom(want: string | null, allowed: readonly SectionKey[]): SectionKey {
  return isSection(want) && (allowed.includes(want) || ADDRESS_ONLY.includes(want)) ? want : (allowed[0] ?? 'active');
}

/**
 * The default tab (no tab in the address) depends on who looks (Overview for the owner and staff), and only the
 * browser knows who that is. Until the session answers, a bare address holds its tab area back
 * instead of drawing Active emotes and flipping; an address that names a tab never waits.
 */
export const holdsDefaultTab = (asked: string | null, sessionKnown: boolean): boolean => !asked && !sessionKnown;

/** The owner's own tabs (Overview first) arrive with the session, so a device that was signed in keeps the strip's row but draws nothing in it until then. */
export const holdsTabStrip = (sessionKnown: boolean): boolean => !sessionKnown;

/** Which rail row a /me page belongs to. */
export function railKeyForPath(path: string): RailKey {
  if (path === '/me' || path.startsWith('/me/upload')) return 'uploads';
  if (path.startsWith('/me/channels')) return 'channels';
  if (path.startsWith('/me/cosmetics')) return 'cosmetics';
  if (path.startsWith('/me/notifications')) return 'notifications';
  return null;
}

// Short on the tab row, so the words fit a narrow window before the row falls back to icons
// (owner rule 2026/12/03); NAME has the full names for screen readers and the icon tooltip.
const LABEL: Record<SectionKey, string> = {
  overview: 'Overview',
  active: 'Active',
  uploads: 'Uploads',
  standing: 'Standing',
  sets: 'Sets',
  cosmetics: 'Cosmetics',
  activity: 'Activity',
  notifications: 'Notifications',
  editors: 'Editors',
};
const NAME: Partial<Record<SectionKey, string>> = {
  active: 'Active emotes',
  uploads: 'Uploaded emotes',
  standing: 'Upload standing',
  sets: 'Emote sets',
};
const ICON: Record<SectionKey, RailItem['icon']> = {
  overview: 'gauge',
  active: 'emote',
  uploads: 'upload',
  standing: 'trending',
  sets: 'folder',
  cosmetics: 'brush',
  activity: 'activity',
  notifications: 'bell',
  editors: 'users',
};

/** The profile's rail: the same public rows for every viewer (Active emotes, Cosmetics, Uploaded emotes, Upload standing, Emote sets, Activity), the current one marked. */
export function profileRail(accountId: string, current: RailKey, activity: boolean): RailGroup[] {
  const item = (k: SectionKey): RailItem => ({ href: sectionHref(accountId, k), label: LABEL[k], name: NAME[k], icon: ICON[k], current: current === k });
  // Upload standing is public (ADR 0041, amendment 2), right after Uploaded emotes.
  const keys: SectionKey[] = activity ? [...RAIL_SECTIONS] : RAIL_SECTIONS.filter((k) => k !== 'activity');
  return [{ items: keys.map(item) }];
}

/**
 * The pages that have no row in the profile rail (the /me page Upload, and the
 * off-rail sections Overview and Notifications), as the extra tab the phone strip shows while you are on one, so the strip always
 * says where you are. Null on every other page.
 */
export function stripExtra(path: string, section?: SectionKey | null): RailItem | null {
  const at = (base: string) => path === base || path.startsWith(`${base}/`);
  if (at('/me/upload')) return { href: '/me/upload', label: 'Upload', icon: 'upload', current: true };
  if (path.startsWith('/users/') && (section === 'overview' || section === 'notifications' || section === 'editors'))
    return { href: `${path.split('/').slice(0, 3).join('/')}/${section}`, label: LABEL[section], name: NAME[section], icon: ICON[section], current: true };
  return null;
}

/** The strip's tabs: the rail's rows, plus `extra` marked current (and then no other tab is). */
export function stripTabs(groups: RailGroup[], extra: RailItem | null): RailItem[] {
  const flat = groups.flatMap((g) => g.items);
  return extra ? [...flat.map((i) => ({ ...i, current: false })), extra] : flat;
}

/**
 * The profile's tab row, in this order: the owner's Overview, Active emotes, Cosmetics, Uploaded
 * emotes, Upload standing (public), Emote sets, then Activity last. Everyone else gets the public rows in that same order.
 * Exactly one tab is current.
 */
export function profileTabs(accountId: string, r: Relation, section: SectionKey, path: string, activity: boolean): RailItem[] {
  // Overview is the owner's own dashboard: a tab of its own, first, wherever they came from.
  const overview: RailItem[] = r.mine || staffView(r) ? [{ href: sectionHref(accountId, 'overview'), label: LABEL.overview, icon: ICON.overview, current: section === 'overview' }] : [];
  const extra = stripExtra(path, section === 'overview' ? null : section);
  // Upload standing is one of the public rows (amendment 2), right after Uploaded emotes.
  const row = stripTabs(profileRail(accountId, section, activity), extra);
  // Activity is the last tab.
  const last = row.filter((t) => t.href === sectionHref(accountId, 'activity'));
  return [...overview, ...row.filter((t) => !last.includes(t)), ...last];
}

/** An account's emote sets (yours, or one you edit); without an account, the profile it lands on. */
export const setsHref = (owner: string | null | undefined) => (owner ? sectionHref(owner, 'sets') : '/me');

/** Your notifications: the owner-only tab on your profile (the old /me/notifications opens it). */
export const notificationsHref = (me: string | null | undefined) => (me ? sectionHref(me, 'notifications') : '/me/notifications');
