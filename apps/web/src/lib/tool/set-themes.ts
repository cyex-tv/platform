// The words and choices of the Themes tab (SetThemes.svelte). Pure, so it is tested.
import { count } from '$lib/format';
import type { SetThemesFieldsFragment, SetThemeSlotsQuery } from '$lib/gql/graphql';

type Theme = SetThemesFieldsFragment['themes'][number];
type Slot = SetThemeSlotsQuery['setThemeSlots'][number];

/** 2026-12-26 as the site writes dates. */
export const themeDate = (d: string) => d.replaceAll('-', '/');

/** The line under a look's name. */
export function lookLine(t: Theme | null): string {
  if (!t) return 'The set as you built it';
  const n = `${count(t.versions)} ${t.versions === 1 ? 'emote' : 'emotes'} changed`;
  return t.automatic ? `${n} · automatic` : n;
}

/** What a row offers: the normal emote, the approved versions, and a hand-picked one that isn't among them. */
export function options(s: Slot): { emote: Slot['emote']; normal: boolean; on: boolean }[] {
  const others = s.suggestions.filter((e) => e.id !== s.emote.id);
  const v = s.version;
  if (v && v.id !== s.emote.id && !others.some((e) => e.id === v.id)) others.push(v);
  const shown = v?.id ?? s.emote.id;
  return [s.emote, ...others].map((emote, i) => ({ emote, normal: i === 0, on: emote.id === shown }));
}
