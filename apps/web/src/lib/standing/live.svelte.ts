// The live standing rules for copy that quotes them (the profile's standing, the guidelines). It
// starts as the defaults, so the first paint (and the prerendered guidelines) says what it said
// before, then asks the API once per page load and swaps the numbers in where they differ. A
// failed read keeps the defaults: the words are a guide, the API decides.
import { browser } from '$app/environment';
import { gqlPublic } from '$lib/api';
import { STANDING_RULES } from '$lib/queries';
import { DEFAULT_RULES, rulesOf, type StandingRules } from './rules';

let current = $state<StandingRules>({ ...DEFAULT_RULES });
let asked: Promise<void> | null = null;

/** The rules as known now: the defaults until the API answers. Reactive. */
export function standingRules(): StandingRules {
  return current;
}

/** Sets them from an answer the caller already has (the admin page after a save). */
export function setStandingRules(r: StandingRules): void {
  current = rulesOf(r);
}

/** Asks the API for the live rules, once per page load (in the browser only). */
export function loadStandingRules(): Promise<void> {
  if (!browser) return Promise.resolve();
  asked ??= gqlPublic(STANDING_RULES, {})
    .then((r) => {
      current = rulesOf(r.standingSettings);
    })
    .catch(() => {
      asked = null;
    });
  return asked;
}
