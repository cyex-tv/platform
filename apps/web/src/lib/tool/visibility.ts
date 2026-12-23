// An emote's three visibility states (ADR 0020): creators choose public or private (the two
// flags below); staff also take an emote off the listings (unlisted). The emote page marks them.
import type { EmoteVisibility } from '$lib/api';
import type { IconName } from '$lib/components/Icon.svelte';

export const VISIBILITY_OPTIONS: { value: EmoteVisibility; label: string; icon: IconName }[] = [
  { value: 'PUBLIC', label: 'Public', icon: 'users' },
  { value: 'UNLISTED', label: 'Unlisted', icon: 'link' },
  { value: 'PRIVATE', label: 'Private', icon: 'shield' },
];

/**
 * The two flags a creator sets (upload and edit, ADR 0020 amendment 2026/11/22): everything else
 * is public by default. Unlisted is for moderators only, and NSFW emotes aren't allowed.
 */
export const FLAG_HINT = {
  overlaying: 'Overlays the previous emote (zero-width), like a hat or rain.',
  private: 'Only for your own channel. Nobody else can find it or add it to theirs.',
} as const;

/** The same in a few words, for one-line rows (the upload form). */
export const FLAG_HINT_SHORT = { overlaying: 'Sits on the emote before it', private: 'Only for your own channel' } as const;

/** The same states as staff see them on someone else's emote (the Emote flags panel, ADR 0024). */
export const STAFF_VISIBILITY_HINT: Record<EmoteVisibility, string> = {
  PUBLIC: 'Shown in search, browse, and on the creator’s page.',
  UNLISTED: 'Hidden from search and browse. Anyone with the link can still view it and add it to their sets.',
  PRIVATE: 'Only the owner and their editors can add it to sets. It still appears in chat for sets that already include it.',
};

/** The visibility of an emote as the API answers it; older answers only carry `flags.private`. */
export function visibilityOf(e: { visibility?: EmoteVisibility | null; flags: { private: boolean } }): EmoteVisibility {
  return e.visibility ?? (e.flags.private ? 'PRIVATE' : 'PUBLIC');
}
