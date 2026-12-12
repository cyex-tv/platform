// The live emote name rules: which scripts staff have switched off (only new names are held to
// it). Asked once per page load the first time a name field checks a name; until the answer comes,
// and when it can't be had, nothing counts as off: the API checks again either way.
import { browser } from '$app/environment';
import { gqlPublic } from '$lib/api';
import type { NameRulesQuery } from '$lib/gql/graphql';
import { NAME_RULES } from '$lib/queries';
import { nameProblem } from '$lib/rules';

export type NameRules = NameRulesQuery['nameRules'];

let current = $state<NameRules | null>(null);
let asked: Promise<void> | null = null;

/** The rules as known now, or null before the API answered. Reactive. */
export function nameRules(): NameRules | null {
  return current;
}

/** Sets them from an answer the caller already has (the admin page after a save). */
export function setNameRules(r: NameRules): void {
  current = r;
}

/** Asks the API for the live rules, once per page load (in the browser only). */
export function loadNameRules(): Promise<void> {
  if (!browser) return Promise.resolve();
  asked ??= gqlPublic(NAME_RULES, {})
    .then((r) => {
      current = r.nameRules;
    })
    .catch(() => {
      // Kept as asked: a failed read means the defaults (nothing off) for this page load.
    });
  return asked;
}

/** An emote name's problem against the live rules (`nameProblem`), asking for them on first use. */
export function liveNameProblem(raw: string): string | null {
  if (!asked) queueMicrotask(() => void loadNameRules());
  return nameProblem(raw, current);
}
