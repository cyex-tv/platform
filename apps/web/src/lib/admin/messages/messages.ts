// Messages staff write to accounts (ADR 0123): the limits as the API counts them, the words for
// places and tones, and the pure parts of the recipient list and the sent list.
import type { AnnouncementType, SentMessageFieldsFragment, StaffMessageTone } from '$lib/gql/graphql';
import { clean } from '$lib/format';

export const RECIPIENTS_MAX = 100;
export const TITLE_MAX = 80;
export const TEXT_MAX = 1000;
/** Sent messages on one page, as the API answers them. */
export const PAGE = 50;

export const PLACES: { value: AnnouncementType; label: string }[] = [
  { value: 'INBOX', label: 'Inbox' },
  { value: 'BANNER', label: 'Banner' },
  { value: 'POPUP', label: 'Pop-up' },
];
export const TONE: Record<StaffMessageTone, string> = { INFO: 'Info', WARNING: 'Warning' };

/** Trimmed length in code points, as the API counts it. */
export const length = (text: string): number => [...text.trim()].length;

/** "Inbox, Pop-up", always in the same order. */
export const placesOf = (types: readonly AnnouncementType[]): string => PLACES.filter((p) => types.includes(p.value)).map((p) => p.label).join(', ');

export type Recipient = { id: string; name: string | null; avatar: string | null };

/** `list` with the new ones after it, each account once, never over the limit; `refused` didn't fit. */
export function addRecipients(list: readonly Recipient[], more: readonly Recipient[]): { list: Recipient[]; refused: number } {
  const out = [...list];
  const have = new Set(out.map((r) => r.id));
  let refused = 0;
  for (const r of more) {
    if (have.has(r.id)) continue;
    if (out.length >= RECIPIENTS_MAX) {
      refused++;
      continue;
    }
    have.add(r.id);
    out.push(r);
  }
  return { list: out, refused };
}

/** Rows of an older page after the ones shown, never one twice. */
export function appendOlder<T extends { id: string }>(shown: readonly T[], older: readonly T[]): T[] {
  const have = new Set(shown.map((m) => m.id));
  return [...shown, ...older.filter((m) => !have.has(m.id))];
}

/** Who it came from, for staff: the recipients of a "cyex.tv" message never read the name. */
export function fromLine(m: Pick<SentMessageFieldsFragment, 'showSender' | 'sentBy'>): string {
  const name = m.sentBy ? clean(m.sentBy.displayName) : 'a deleted account';
  return m.showSender ? name : `cyex.tv, by ${name}`;
}
