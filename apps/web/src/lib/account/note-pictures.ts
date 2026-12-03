// The pictures a notification row can show, looked up once per list: the emotes the emote
// notifications are about (one request for all of them) and the people the editor ones are about
// (their avatar, one lookup each). The notification list itself carries only IDs in its payload.
// A lookup that fails or finds nothing leaves the row on its type icon.
import { gql } from '$lib/api';
import type { Picture } from '$lib/emote';
import { ACCOUNT, NOTE_EMOTES } from '$lib/queries';
import { pictureOf, type NotePic } from './notifications';

export type NotePictures = { emotes: Record<string, Picture>; people: Record<string, string> };

/** The most distinct people looked up per list (each one is a request). */
export const MAX_PEOPLE = 12;

/** The distinct things the notes are about, emotes and people. */
export function wanted(notes: { kind: string; payload: string }[], max = MAX_PEOPLE): { emotes: string[]; people: string[] } {
  const emotes = new Set<string>();
  const people = new Set<string>();
  for (const n of notes) {
    const p = pictureOf(n.kind, n.payload);
    if (!p) continue;
    if (p.kind === 'emote') emotes.add(p.id);
    else if (people.size < max) people.add(p.id);
  }
  return { emotes: [...emotes].slice(0, 100), people: [...people] };
}

/** The picture of one note from what was looked up, or null (the row keeps its icon). */
export function pictureFor(pic: NotePic | undefined, have: NotePictures): { kind: 'emote'; emote: Picture } | { kind: 'person'; avatar: string } | null {
  if (!pic) return null;
  if (pic.kind === 'emote') {
    const e = have.emotes[pic.id];
    return e ? { kind: 'emote', emote: e } : null;
  }
  const a = have.people[pic.id];
  return a ? { kind: 'person', avatar: a } : null;
}

/** Looks up what the notes show. Never throws: a failure is just no pictures. */
export async function loadPictures(notes: { kind: string; payload: string }[], known: NotePictures): Promise<NotePictures> {
  const w = wanted(notes);
  const emotes = { ...known.emotes };
  const people = { ...known.people };
  const missingEmotes = w.emotes.filter((id) => !(id in emotes));
  const missingPeople = w.people.filter((id) => !(id in people));
  await Promise.all([
    missingEmotes.length
      ? gql(NOTE_EMOTES, { ids: missingEmotes })
          .then((r) => {
            for (const e of r.emotes) if (e.host && e.files.some((f) => f.name === '1x.webp')) emotes[e.id] = e;
          })
          .catch(() => {})
      : null,
    ...missingPeople.map((id) =>
      gql(ACCOUNT, { id })
        .then((r) => {
          if (r.account?.avatar) people[id] = r.account.avatar;
        })
        .catch(() => {}),
    ),
  ]);
  return { emotes, people };
}
