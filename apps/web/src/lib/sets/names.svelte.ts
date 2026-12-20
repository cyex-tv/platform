// "Names in <set>": every name one emote has in one set, in one dialog for the whole site
// (EmoteNamesDialog in the root layout). A set can hold the same emote several times under
// different names (aliases, ADR 0071); each name is a slot and counts against the capacity. The
// dialog renames and removes each name and adds more; it reads the set's names itself when it
// opens. Opened from the set editor's pencil, the emote page's set picker, the browse tiles and
// their menu, Add emotes, the emote editor, and a quick add that hit a name clash.
import { ApiError } from '$lib/api';
import type { Picture } from '$lib/emote';

/** What changed in the set: the openers follow it (the same shape as the set editor's changes). */
export type NamesChange =
  | { kind: 'add'; id: string; name: string }
  | { kind: 'remove'; id: string; name: string; stillIn: boolean }
  | { kind: 'rename'; id: string; from: string; to: string };

export type NamesRequest = {
  /** The set; `label` is how the dialog names it ("Main", "nora_byte · Main"). */
  set: { id: string; label: string };
  emote: {
    id: string;
    /** The emote's own name. */
    name: string;
    /** Who uploaded it, by name. */
    owner?: string | null;
    picture?: Picture | null;
  };
  /** The add field starts with this (a quick add that clashed: the emote's own name). */
  start?: string;
  /** Continue a multi-selection only after a save or an explicit skip. */
  next?: () => void;
  /** After every change, while the dialog stays open. */
  onchange?: (change: NamesChange) => unknown;
};

export const emoteNames = $state<{ request: NamesRequest | null }>({ request: null });

/** Opens the dialog for one emote and set. */
export function openNames(request: NamesRequest) {
  emoteNames.request = request;
}

export function closeNames() {
  emoteNames.request = null;
}

/** The words for a name already used in the set: by this emote (`own`) or by another one. */
export function nameUsed(name: string, own: boolean): string {
  return own ? `This emote is already in the set as ${name}.` : `Another emote in this set is already called ${name}.`;
}

/**
 * The words for a refused add or rename of a set slot, by the API's error code. `own` says whether
 * the clashing name is one of this emote's (the API answers `name_taken` for a rename onto it).
 */
export function slotProblem(err: unknown, name: string, own?: boolean): string {
  const code = err instanceof ApiError ? err.code : '';
  switch (code) {
    case 'name_taken':
      return nameUsed(name, own ?? false);
    case 'already_in_set':
      return nameUsed(name, own ?? true);
    case 'set_full':
      return 'This set is full. Remove an emote first.';
    case 'member_ambiguous':
      return 'This emote is in the set more than once; name the one to change.';
    default:
      // bad_name and name_script_off (and the rest) come with plain words from the API.
      return err instanceof Error && err.message ? err.message : 'Couldn’t save the name. Try again.';
  }
}

/** A name clash during a quick add opens the names dialog. */
export function isNameClash(err: unknown): boolean {
  return err instanceof ApiError && (err.code === 'name_taken' || err.code === 'already_in_set');
}
