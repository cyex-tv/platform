// Account editors (ADR 0014): what each permission allows, in the words the Editors page and its
// permissions dialog use, and what the signed-in account may do on someone else's account.
import type { EditorPermission } from '$lib/gql/graphql';

export type PermissionInfo = { key: EditorPermission; label: string; line: string; reserved?: boolean };
export type PermissionGroup = {
  label: string;
  note?: string;
  /** Its permissions count only on a grant covering every set (the API's rule for emotes). */
  needsAllSets?: boolean;
  items: PermissionInfo[];
};

/** The dialog's groups, in order. `reserved` flags are stored now and checked once their feature exists. */
export const GROUPS: PermissionGroup[] = [
  {
    label: 'Emote sets',
    items: [
      { key: 'EMOTES', label: 'Edit set emotes', line: 'Add, remove, and rename emotes in sets.' },
      { key: 'SETS', label: 'Create and manage sets', line: 'Create, rename, delete, and resize sets, and choose the active set.' },
    ],
  },
  {
    label: 'Emotes',
    needsAllSets: true,
    items: [
      { key: 'EMOTE_UPLOAD', label: 'Upload', line: 'Upload emotes to this account.' },
      { key: 'EMOTE_MANAGE', label: 'Manage', line: 'Rename, retag, hide, and delete this account’s emotes.' },
    ],
  },
  {
    label: 'Profile',
    items: [{ key: 'PROFILE', label: 'Cosmetics and profile', line: 'Choose the account’s active badge and paint.' }],
  },
  {
    label: 'Channels',
    items: [{ key: 'CHANNELS', label: 'Channel settings', line: 'Manage channel settings, such as personal emotes.' }],
  },
  {
    label: 'Billing and subscription',
    note: 'Saved now and applied once subscriptions launch.',
    items: [
      { key: 'BILLING_PAYMENT', label: 'Manage payment methods', line: 'Update payment methods.', reserved: true },
      { key: 'BILLING_SUBSCRIPTION', label: 'Manage subscription', line: 'Start, change, or cancel the subscription.', reserved: true },
    ],
  },
  {
    label: 'Editors',
    items: [{ key: 'EDITORS', label: 'Manage editors', line: 'Add and remove editors within their own permissions.' }],
  },
];

/**
 * Every permission, in the dialog's order. `EMOTE_TRANSFER` is retired (ADR 0014, amendment
 * 2026/11/22): only an emote's owner gives it away, so it is never offered, listed or phrased.
 */
export const PERMISSIONS: PermissionInfo[] = GROUPS.flatMap((g) => g.items);

const ORDER = PERMISSIONS.map((p) => p.key);

/** What each permission lets someone do, as a verb phrase ("edit set emotes, manage sets and manage editors"). */
const SHORT: Record<Exclude<EditorPermission, 'EMOTE_TRANSFER'>, string> = {
  EMOTES: 'edit set emotes',
  SETS: 'manage sets',
  CHANNELS: 'change channel settings',
  EMOTE_UPLOAD: 'upload emotes',
  EMOTE_MANAGE: 'manage emotes',
  PROFILE: 'edit the profile',
  BILLING_PAYMENT: 'manage payment methods',
  BILLING_SUBSCRIPTION: 'manage the subscription',
  EDITORS: 'manage editors',
};

/** Permissions in the dialog's order, without repeats. */
export function ordered(perms: readonly EditorPermission[]): EditorPermission[] {
  return ORDER.filter((k) => perms.includes(k));
}

/** "edit set emotes and manage sets" for a list of permissions; "do everything" when every listed one is there. */
export function permissionPhrase(perms: readonly EditorPermission[]): string {
  const list = ordered(perms);
  if (list.length === ORDER.length) return 'do everything';
  const names = list.map((k) => SHORT[k as keyof typeof SHORT]);
  if (names.length < 2) return names[0] ?? 'do nothing';
  return `${names.slice(0, -1).join(', ')} and ${names[names.length - 1]}`;
}

/** The same, to start a line: "Edit set emotes and manage sets", "Everything" or "Nothing". */
export function permissionLabels(perms: readonly EditorPermission[]): string {
  const p = permissionPhrase(perms);
  if (p === 'do everything') return 'Everything';
  if (p === 'do nothing') return 'Nothing';
  return p.charAt(0).toUpperCase() + p.slice(1);
}

/** Ticks or unticks one permission. Each stands alone: Sets no longer brings Channel settings. */
export function toggle(perms: readonly EditorPermission[], key: EditorPermission, on: boolean): EditorPermission[] {
  return ordered(on ? [...perms, key] : perms.filter((k) => k !== key));
}

/** Whether every permission you may grant is ticked. */
export function allOn(perms: readonly EditorPermission[], offer: readonly PermissionInfo[]): boolean {
  return offer.length > 0 && offer.every((p) => perms.includes(p.key));
}

/** "Everything": every permission you may grant, or none. */
export function setAll(on: boolean, offer: readonly PermissionInfo[]): EditorPermission[] {
  return on ? ordered(offer.map((p) => p.key)) : [];
}

/** A tickbox over several permissions: all ticked, some (indeterminate), or none. */
export type Tri = 'all' | 'some' | 'none';

/** Where a set of tickboxes stands, counting only the ones you may grant. */
export function triState(perms: readonly EditorPermission[], offer: readonly PermissionInfo[]): Tri {
  const on = offer.filter((p) => perms.includes(p.key)).length;
  if (on === 0) return 'none';
  return on === offer.length ? 'all' : 'some';
}

/** A group's heading tickbox: ticks or unticks every permission in it that you may grant, leaving the rest. */
export function setGroup(perms: readonly EditorPermission[], group: PermissionGroup, held: ReadonlySet<EditorPermission>, on: boolean): EditorPermission[] {
  const keys = group.items.filter((p) => held.has(p.key)).map((p) => p.key);
  return ordered(on ? [...perms, ...keys] : perms.filter((k) => !keys.includes(k)));
}

type Grant = { account: { id: string }; permissions: readonly EditorPermission[]; allSets?: boolean; setIds?: readonly string[] };

/** What you may do on `ownerId`'s account: every permission when it's yours. */
export function grantOn(grants: readonly Grant[] | null | undefined, ownerId: string | null | undefined, me: string | null | undefined) {
  if (!ownerId) return new Set<EditorPermission>();
  if (ownerId === me) return new Set<EditorPermission>(ORDER);
  return new Set<EditorPermission>(grants?.find((g) => g.account.id === ownerId)?.permissions ?? []);
}

/** The flags you may hand out on an account: the ones you hold there. */
export function grantable(held: ReadonlySet<EditorPermission>): PermissionInfo[] {
  return PERMISSIONS.filter((p) => held.has(p.key));
}

// Which sets an editor works on: every set (new ones too), or a list.

export type Scope = { all: true } | { all: false; ids: readonly string[] };

export const ALL_SETS: Scope = { all: true };

export function scopeOf(g: { allSets?: boolean; setIds?: readonly string[] } | null | undefined): Scope {
  if (!g || g.allSets !== false) return ALL_SETS;
  return { all: false, ids: [...(g.setIds ?? [])] };
}

/** Ticks or unticks one set. Unticking the last one goes back to every set. */
export function toggleSet(scope: Scope, id: string, on: boolean): Scope {
  const now = scope.all ? [] : scope.ids;
  const ids = on ? [...new Set([...now, id])] : now.filter((x) => x !== id);
  return ids.length ? { all: false, ids } : ALL_SETS;
}

/** What the scope button reads: "All sets", the set's name, or "3 sets". */
export function scopeLabel(scope: Scope, sets: readonly { id: string; name: string }[]): string {
  if (scope.all) return 'All sets';
  if (scope.ids.length === 1) return sets.find((s) => s.id === scope.ids[0])?.name ?? '1 set';
  return `${scope.ids.length} sets`;
}

/** What the API takes: no IDs for every set. */
export function scopeInput(scope: Scope): string[] {
  return scope.all ? [] : [...scope.ids];
}

/** Whether `inner` covers nothing `outer` doesn't. */
export function within(inner: Scope, outer: Scope): boolean {
  if (outer.all) return true;
  if (inner.all) return false;
  return inner.ids.every((id) => outer.ids.includes(id));
}

/** Whether a grant lets someone work on one set. */
export function covers(scope: Scope, setId: string): boolean {
  return scope.all || scope.ids.includes(setId);
}

/** Whether you may change or remove an editor holding `theirs` on `theirScope`: only within your own. */
export function canManage(
  held: ReadonlySet<EditorPermission>,
  theirs: readonly EditorPermission[],
  mine: Scope = ALL_SETS,
  theirScope: Scope = ALL_SETS,
): boolean {
  return held.has('EDITORS') && theirs.every((p) => held.has(p)) && within(theirScope, mine);
}

// Emotes belong to the account, not to a set: the emote permissions count only on a grant that
// covers every set (the API refuses them otherwise).

export const EMOTE_PERMISSIONS: readonly EditorPermission[] = ['EMOTE_UPLOAD', 'EMOTE_MANAGE'];

type EmoteGrant = { account: { id: string }; permissions: readonly EditorPermission[]; allSets?: boolean };

/** What a grant lets you do, as the API checks it: the emote permissions drop out on a set-limited grant. */
export function effective(g: { permissions: readonly EditorPermission[]; allSets?: boolean }): EditorPermission[] {
  const perms = ordered(g.permissions);
  return g.allSets === false ? perms.filter((p) => !EMOTE_PERMISSIONS.includes(p)) : perms;
}

/** `permissionPhrase` for what a grant really lets them do: a set-limited grant drops the emote permissions. */
export function effectivePhrase(g: { permissions: readonly EditorPermission[]; allSets?: boolean }): string {
  return permissionPhrase(effective(g));
}

/** `permissionLabels` for what a grant really lets them do. */
export function effectiveLabels(g: { permissions: readonly EditorPermission[]; allSets?: boolean }): string {
  return permissionLabels(effective(g));
}

/** Whether a grant holds emote permissions that its set limit switches off. */
export function emotePermissionsIdle(g: { permissions: readonly EditorPermission[]; allSets?: boolean }): boolean {
  return g.allSets === false && g.permissions.some((p) => EMOTE_PERMISSIONS.includes(p));
}

/** Whether you may use one emote permission on `ownerId`'s emotes: always on your own. */
export function emoteCan(
  grants: readonly EmoteGrant[] | null | undefined,
  ownerId: string | null | undefined,
  me: string | null | undefined,
  key: EditorPermission,
): boolean {
  if (!ownerId || !me) return false;
  if (ownerId === me) return true;
  const g = grants?.find((x) => x.account.id === ownerId);
  return !!g && effective(g).includes(key);
}

export type UploadTarget = { id: string; displayName: string; self: boolean };

/** Who you can upload for: yourself first, then the accounts where you hold Upload, by name. */
export function uploadTargets(
  me: { id: string; displayName: string } | null | undefined,
  grants: readonly (EmoteGrant & { account: { id: string; displayName: string } })[] | null | undefined,
): UploadTarget[] {
  if (!me) return [];
  const others = (grants ?? [])
    .filter((g) => g.account.id !== me.id && effective(g).includes('EMOTE_UPLOAD'))
    .map((g) => ({ id: g.account.id, displayName: g.account.displayName, self: false }))
    .sort((a, b) => a.displayName.localeCompare(b.displayName));
  return [{ id: me.id, displayName: me.displayName, self: true }, ...others];
}

/**
 * Where the owner can give their emote: the accounts where they hold Upload, so nobody gets an
 * emote from someone they never trusted (themselves left out: it's theirs already).
 */
export function transferTargets(
  me: { id: string; displayName: string } | null | undefined,
  grants: readonly (EmoteGrant & { account: { id: string; displayName: string } })[] | null | undefined,
  ownerId: string | null | undefined,
): UploadTarget[] {
  return uploadTargets(me, grants).filter((t) => t.id !== ownerId);
}

/** The most editors an account can have (the API's `too_many_editors`). */
export const MAX_EDITORS = 50;

/** The page of an account you edit, in your own set list (`/me/sets` reads `?owner=`, not a #hash). */
export function ownerSetsHref(ownerId: string): string {
  return `/me/sets?owner=${encodeURIComponent(ownerId)}`;
}

/**
 * What you may do with one set, as the API checks it: the owner everything; staff with
 * `sets.edit_any` (or `global_set.edit` for the global set) everything; an account editor with
 * Sets everything on the sets their grant covers; with Emotes, the emotes; a per-set editor the
 * emotes and the name. Visibility and delete are the owner's and Sets', not a per-set editor's.
 * `entries` is staff with only `sets.edit_entries`: the emotes and the name, not deleting.
 */
export type SetAccess = { emotes: boolean; rename: boolean; manage: boolean };

export function setAccess(a: { owner: boolean; setEditor: boolean; staff: boolean; held: ReadonlySet<EditorPermission>; entries?: boolean }): SetAccess {
  const manage = a.owner || a.staff || a.held.has('SETS');
  const rename = manage || a.setEditor || !!a.entries;
  return { manage, rename, emotes: rename || a.held.has('EMOTES') };
}
