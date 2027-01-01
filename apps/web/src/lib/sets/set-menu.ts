// What a set's menu offers you (ADR 0014 and 0017; ADR 0107: the name, the slots and the tags are
// changed with Edit on the set's page), as the API checks it: deleting for the owner, account editors
// with Sets covering it and staff (not a per-set editor); "Set active" on each of the owner's
// channels you change, as the owner or an account editor with Sets or Channel settings.
import type { EditorPermission, SetMenuQuery } from '$lib/gql/graphql';
import { covers, grantOn, scopeOf } from '$lib/tool/editors';

export type MenuSet = { id: string; name: string; kind: string; ownerId: string | null; capacity?: number; isDefault?: boolean; /** A further personal set staff made (ADR 0120). */ isExtra?: boolean };

export type ChannelChoice = { platform: string; platformChannelId: string; login: string; active: boolean };

export type MenuRights = {
  remove: boolean;
  channels: ChannelChoice[];
};

export type SetAction =
  | { kind: 'copy' }
  | { kind: 'copy-id' }
  | { kind: 'active'; platform: string; platformChannelId: string; login: string }
  | { kind: 'page' }
  | { kind: 'delete' };

export const NO_RIGHTS: MenuRights = { remove: false, channels: [] };

export function menuRights(set: MenuSet, data: SetMenuQuery | null | undefined, me: string | null | undefined, staff: boolean): MenuRights {
  if (!data || !me) return NO_RIGHTS;
  const owner = !!set.ownerId && set.ownerId === me;
  const grant = data.editorOf.find((g) => g.account.id === set.ownerId);
  const covered = !!grant && covers(scopeOf(grant), set.id);
  const held: ReadonlySet<EditorPermission> = owner ? grantOn([], me, me) : covered ? grantOn(data.editorOf, set.ownerId, me) : new Set();
  // The sets every account gets (the default set and its own personal set) are only deleted by staff
  // with sets.edit_any or sets.delete (`staff`), as the API rules.
  const kept = (set.kind === 'PERSONAL' && !set.isExtra) || !!set.isDefault;
  const remove = set.kind !== 'GLOBAL' && set.kind !== 'EVENT' && (kept ? staff : owner || staff || held.has('SETS'));
  const canPick = set.kind === 'CHANNEL' && (owner || held.has('SETS') || held.has('CHANNELS'));
  const seen = new Set<string>();
  const channels: ChannelChoice[] = [];
  if (canPick) {
    for (const c of [...data.myChannels, ...data.editorChannels]) {
      const key = `${c.platform}:${c.platformChannelId}`;
      if (seen.has(key) || c.account.id !== set.ownerId) continue;
      seen.add(key);
      channels.push({ platform: c.platform, platformChannelId: c.platformChannelId, login: c.login, active: c.activeSetId === set.id });
    }
  }
  return { remove, channels };
}


/** The set's public address. */
export const setLink = (origin: string, id: string) => `${origin}/sets/${encodeURIComponent(id)}`;

/** Shift+F10 or the context-menu key: open the menu from the keyboard (a browser may not turn them into a contextmenu event). */
export function isMenuKey(e: KeyboardEvent): boolean {
  return e.key === 'ContextMenu' || (e.key === 'F10' && e.shiftKey);
}