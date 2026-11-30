// The emote page's Activity tab (owner request 2026/11/30): what happened to the emote itself,
// from `emoteLifecycle` (never set changes: those are the Channels tab's). Pure: each line's
// sentence and icon, unit tested.
import type { IconName } from '$lib/components/Icon.svelte';
import type { EmoteLifecycleKind } from '$lib/gql/graphql';
import { clean } from '$lib/format';

export type LifecycleLine = {
  id: string;
  kind: EmoteLifecycleKind;
  at: string;
  detail?: string | null;
  previous?: string | null;
  actor?: { id: string; displayName: string; avatar?: string | null } | null;
};

const VISIBILITY: Record<string, string> = { PUBLIC: 'public', UNLISTED: 'unlisted', PRIVATE: 'private' };

/** The line's sentence, without who did it (the row adds "by …" when the API names them). */
export function sentence(l: LifecycleLine): string {
  const d = l.detail ? clean(l.detail) : '';
  switch (l.kind) {
    case 'UPLOADED':
      return 'Uploaded';
    case 'APPROVED':
      return 'Approved for the public listing';
    case 'DENIED':
      return 'Denied for the public listing';
    case 'PERSONAL_APPROVED':
      return 'Approved for personal use';
    case 'PERSONAL_DENIED':
      return 'Denied for personal use';
    case 'VISIBILITY_CHANGED':
      return d ? `Made ${VISIBILITY[l.detail ?? ''] ?? d.toLowerCase()}` : 'Visibility changed';
    case 'RENAMED':
      return l.previous && d ? `Renamed from ${clean(l.previous)} to ${d}` : d ? `Renamed to ${d}` : 'Renamed';
    case 'RETAGGED':
      return d ? `Tags changed to ${d}` : 'Tags removed';
    case 'TRANSFERRED':
      return d ? `Transferred to ${d}` : 'Transferred to another account';
    case 'DELETED':
      return 'Deleted';
    case 'TAKEN_DOWN':
      return 'Taken down';
    case 'RESTORED':
      return 'Restored';
    default:
      return unreachable(l.kind);
  }
}

/** Fails to compile when a new kind has no sentence above. */
function unreachable(kind: never): string {
  return String(kind);
}

export function iconOf(kind: EmoteLifecycleKind): IconName {
  switch (kind) {
    case 'UPLOADED':
      return 'upload';
    case 'APPROVED':
    case 'PERSONAL_APPROVED':
      return 'check';
    case 'DENIED':
    case 'PERSONAL_DENIED':
      return 'x';
    case 'VISIBILITY_CHANGED':
      return 'eye-off';
    case 'RENAMED':
    case 'RETAGGED':
      return 'pencil';
    case 'TRANSFERRED':
      return 'arrow-right';
    case 'RESTORED':
      return 'refresh';
    case 'DELETED':
      return 'trash';
    case 'TAKEN_DOWN':
      return 'shield';
    default:
      return 'activity';
  }
}

/** Lines that read as bad news (tinted red). */
export const isRemoval = (kind: EmoteLifecycleKind) => kind === 'DENIED' || kind === 'PERSONAL_DENIED' || kind === 'DELETED' || kind === 'TAKEN_DOWN';
