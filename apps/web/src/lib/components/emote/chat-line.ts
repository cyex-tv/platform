// The chat preview's message: the text before the emote and the text after it. The emote is
// always there exactly once; it is not text, so it can't be deleted or typed over. Any other
// occurrence of the name the reader types stays plain text.

export type ChatMessage = { before: string; after: string };

/** The whole line, emote name included, stays under this many characters. */
export const CHAT_MAX = 200;

/** What room the text has once the emote's name is counted. */
export const textRoom = (name: string) => Math.max(0, CHAT_MAX - name.length);

/** Splits the default line at the first (only) place the name occurs. */
export function splitDefault(text: string, name: string): ChatMessage {
  const i = name ? text.lastIndexOf(name) : -1;
  return i < 0 ? { before: text, after: '' } : { before: text.slice(0, i), after: text.slice(i + name.length) };
}

/** Typed or pasted text as one line: no line breaks, no control characters, at most `room` long. */
export function sanitize(text: string, room = CHAT_MAX): string {
  return text
    .replace(/[\r\n\u2028\u2029]+/g, ' ')
    .replace(/\u00a0/g, ' ')
    // eslint-disable-next-line no-control-regex
    .replace(/[\u0000-\u0008\u000b-\u001f\u007f]/g, '')
    .slice(0, Math.max(0, room));
}

/** The message cut to `room` characters in all, the text after the emote giving way first. */
export function clampMessage(m: ChatMessage, room: number): ChatMessage {
  const before = sanitize(m.before, room);
  return { before, after: sanitize(m.after, room - before.length) };
}

export const sameMessage = (a: ChatMessage, b: ChatMessage) => a.before === b.before && a.after === b.after;

/**
 * Replaces the characters from `start` to `end` with `insert`. Positions count the emote as one
 * character, between `before` and `after`. A range that covers the emote keeps it: only the text
 * around it goes. Returns the new message and where the caret belongs (same counting).
 */
export function applyEdit(m: ChatMessage, start: number, end: number, insert: string, room: number): { message: ChatMessage; caret: number } {
  const b = m.before.length;
  const s = Math.max(0, Math.min(start, end));
  const e = Math.min(b + 1 + m.after.length, Math.max(start, end));
  // Text characters the range removes (the emote itself is never one of them).
  const removed = Math.max(0, Math.min(e, b) - s) + Math.max(0, e - Math.max(s, b + 1));
  const text = sanitize(insert, room - (b + m.after.length - removed));
  const caret = s + text.length;
  if (s > b) return { message: { before: m.before, after: m.after.slice(0, s - b - 1) + text + m.after.slice(e - b - 1) }, caret };
  if (e > b) return { message: { before: m.before.slice(0, s) + text, after: m.after.slice(e - b - 1) }, caret };
  return { message: { before: m.before.slice(0, s) + text + m.before.slice(e), after: m.after }, caret };
}
