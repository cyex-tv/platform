// The live emote slot numbers for copy that quotes them. They start as the defaults (the first
// paint and prerendered pages), then the API is asked once per page load and the numbers swap in
// where they differ. A failed read keeps the defaults: the words are a guide, the API decides.
import { browser } from '$app/environment';
import { gqlPublic } from '$lib/api';
import { EMOTE_SLOT_RULES } from '$lib/queries';
import { DEFAULT_SLOTS, slotsOf, type SlotRules } from './slots';

let current = $state<SlotRules>({ ...DEFAULT_SLOTS });
let asked: Promise<void> | null = null;

/** The numbers as known now. Reactive. */
export function slotRules(): SlotRules {
  return current;
}

/** Sets them from an answer the caller already has (the admin page after a save). */
export function setSlotRules(r: SlotRules): void {
  current = slotsOf(r);
}

/** Asks the API for the live numbers, once per page load (in the browser only). */
export function loadSlotRules(): Promise<void> {
  if (!browser) return Promise.resolve();
  asked ??= gqlPublic(EMOTE_SLOT_RULES, {})
    .then((r) => {
      current = slotsOf(r.emoteSlotSettings);
    })
    .catch(() => {
      asked = null;
    });
  return asked;
}
