// What the activity renderers (the profile feed, the emote page's feed) share: the icon for each
// kind of line and the rule for when a line says who did it. Pure, so it is tested.
import type { IconName } from '$lib/components/Icon.svelte';
import type { ActivityItem, ActivityKind } from './activity';

/** The icon of each kind of line. A new `ActivityKind` is a type error until it has one. */
export const ICON: Record<ActivityKind, IconName> = {
  added: 'plus',
  removed: 'minus',
  renamed: 'pencil',
  active: 'emote',
  cosmetics: 'brush',
  uploaded: 'upload',
  created: 'folder',
  setRenamed: 'pencil',
  editorAdded: 'user-plus',
  editorRemoved: 'user-minus',
};

/**
 * Whether a line says who did it ("by <name>"): every line with an actor, the account's own and the
 * viewer's own included, except an editor leaving on their own ("X stopped being an editor").
 */
export function namesActor(i: Pick<ActivityItem, 'kind' | 'actor' | 'editor'>): boolean {
  if (!i.actor) return false;
  return !(i.kind === 'editorRemoved' && i.actor.id === i.editor?.id);
}
