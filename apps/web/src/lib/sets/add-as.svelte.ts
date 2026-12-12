// "Add as…": add an emote to a set under a name of your own (an alias). A set can hold the same
// emote several times under different names; each is a slot and counts against the capacity. One
// dialog for the whole site (AddAsDialog in the root layout), opened from every add-to-set place:
// the emote page, the browse tiles and their menu, the set editor's Add emotes, and a quick add
// that hit a name clash ("Add under another name").
import { ApiError, gql } from '$lib/api';
import { ADD_SET_EMOTE } from '$lib/queries';

export type AddAsRequest = {
  setId: string;
  /** The set as the dialog names it ("Main", "nora_byte · Main"). */
  setLabel: string;
  emote: { id: string; name: string };
  /** The name to start from (a clashing quick add: the emote's own name). */
  start?: string;
  /** Names the set already holds, when known: a clash shows before anything is sent. */
  names?: ReadonlySet<string>;
  /** Sends the add; the default is `addSetEmote` with the name. Throws the API's error. */
  send?: (name: string) => Promise<void>;
  /** After a successful add, with the name used. */
  onadded?: (name: string) => void;
};

export const addAs = $state<{ request: AddAsRequest | null }>({ request: null });

/** Opens the dialog for one emote and set. */
export function openAddAs(request: AddAsRequest) {
  addAs.request = request;
}

export function closeAddAs() {
  addAs.request = null;
}

/** Adds `emoteId` to `setId` under `name` (its own name when left out). Throws the API's error. */
export async function addToSet(setId: string, emoteId: string, name?: string): Promise<string> {
  const r = await gql(ADD_SET_EMOTE, { setId, emoteId, input: name ? { name } : null });
  return r.addSetEmote.name;
}

/** The words for a refused add (or rename) of a set slot, by the API's error code. */
export function slotProblem(err: unknown, name: string): string {
  const code = err instanceof ApiError ? err.code : '';
  switch (code) {
    case 'name_taken':
      return `Another emote in this set is already called ${name}.`;
    case 'already_in_set':
      return `This emote is already in the set as ${name}.`;
    case 'set_full':
      return 'This set is full. Remove an emote first.';
    case 'member_ambiguous':
      return 'This emote is in the set more than once; name the one to change.';
    default:
      return err instanceof Error && err.message ? err.message : 'Couldn’t add the emote. Try again.';
  }
}

/** A name clash of a quick add: the toast then offers "Add under another name". */
export function isNameClash(err: unknown): boolean {
  return err instanceof ApiError && (err.code === 'name_taken' || err.code === 'already_in_set');
}
