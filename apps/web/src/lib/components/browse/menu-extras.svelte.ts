// What the tile menu adds on pages about one set or one creator (2026/11/30): "Remove from this
// set" where the viewer may take emotes out of the set the page shows, and "Delete emote" (asked
// first) where they may delete the emote. The API checks both again.
import { editorOf, type Grant } from '$lib/profile/data.svelte';
import { emoteCan } from '$lib/tool/editors';
import { canAny } from '$lib/tool/can-any';
import { session } from '$lib/tool/session.svelte';

/** A permission of the signed-in account (an account read without its permissions has none). */
const can = (p: string) => (session.me?.permissions ?? []).includes(p);
import type { CardEmote } from '../EmoteTile.svelte';

export type MenuExtras = {
  /**
   * The set the page shows, when the viewer may take emotes out of it. `emotes` are the tiles
   * themselves: a set can hold one emote under several names, and a tile is one of them (its
   * `shownName`, or its own name). `names` opens the names this one emote has in the set.
   */
  here?: { id: string; remove: (ids: string[], emotes: CardEmote[]) => Promise<unknown> | void; names?: (e: CardEmote) => void } | null;
  /** Whether the viewer may delete this emote. */
  deletable?: (e: CardEmote) => boolean;
  /** An emote was deleted from the menu: the page drops its tile. */
  ondeleted?: (id: string) => void;
};

/**
 * Who may delete an emote, as the emote page decides it: its owner, an editor of the owner's
 * account with Manage on every set (EMOTE_MANAGE), or staff with `emotes.delete_any`. The
 * editor grants load once, when the first signed-in check needs them.
 */
export function deleteRule(): (e: Pick<CardEmote, 'owner'>) => boolean {
  let grants = $state<readonly Grant[] | null>(null);
  let asked = false;
  return (e) => {
    const me = session.me;
    if (!me) return false;
    if (can('emotes.delete_any')) return true;
    const owner = e.owner?.id;
    if (!owner) return false;
    if (owner === me.id) return true;
    if (!asked) {
      asked = true;
      editorOf()
        .then((g) => (grants = g))
        .catch(() => {});
    }
    return emoteCan(grants, owner, me.id, 'EMOTE_MANAGE');
  };
}

/** Staff who may change this kind of set's emotes (the set editor's rule). */
export function staffEditsSet(kind: string | null | undefined): boolean {
  return canAny('sets.edit_any', 'sets.edit_entries') || (kind === 'GLOBAL' && can('global_set.edit')) || (kind === 'EVENT' && canAny('events.manage', 'events.edit'));
}
