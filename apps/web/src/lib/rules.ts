// The API's rules for names, tags and uploads, checked in the browser first so a mistake shows
// next to the field. The API checks them again; these only save a round trip.

import { unreachableMessage } from './components/problem';

/** An emote file's size cap, as the API's (8 MB; `cyex_tv_media::EmoteRules::MAX_BYTES`). */
export const MAX_UPLOAD_BYTES = 8 * 1024 * 1024;
/** The types the API decodes. */
export const UPLOAD_TYPES = ['image/png', 'image/apng', 'image/gif', 'image/webp', 'image/avif', 'image/jpeg'];
/** The same by extension, for a browser that names no type (some systems don't know .apng). */
const UPLOAD_EXTENSIONS = /\.(png|apng|gif|webp|avif|jpe?g)$/i;
/** What the file picker offers. */
export const UPLOAD_ACCEPT = [...UPLOAD_TYPES, '.png', '.apng', '.gif', '.webp', '.avif', '.jpg', '.jpeg'].join(',');
/** The formats in words, for hints and errors. */
export const UPLOAD_FORMATS = 'GIF, PNG, APNG, JPEG, WebP or AVIF';

/** Tags per emote, and characters per tag, as the API allows. */
export const TAG_MAX = 10;
export const TAG_LENGTH = 32;

/** The symbols an emote name may use besides letters and digits, as the API's name rule. */
export const NAME_SYMBOLS = "_-.:;!?'()<>=+*&#^~";
/** The API's words for a name's length and characters. */
export const NAME_LENGTH_MESSAGE = 'Emote names must be 1 to 100 characters.';
export const NAME_CHARS_MESSAGE = `Names can use letters, digits and ${[...NAME_SYMBOLS].join(' ')}.`;

/**
 * The scripts staff can switch on and off, by the API's ids, each with its Unicode script. The
 * "other" entry stands for every real script without its own entry.
 */
const SCRIPT_TESTS: readonly (readonly [string, RegExp, RegExp])[] = (
  [
    ['latin', 'Latin'],
    ['cyrillic', 'Cyrillic'],
    ['greek', 'Greek'],
    ['armenian', 'Armenian'],
    ['georgian', 'Georgian'],
    ['hebrew', 'Hebrew'],
    ['arabic', 'Arabic'],
    ['syriac', 'Syriac'],
    ['thaana', 'Thaana'],
    ['devanagari', 'Devanagari'],
    ['bengali', 'Bengali'],
    ['gurmukhi', 'Gurmukhi'],
    ['gujarati', 'Gujarati'],
    ['oriya', 'Oriya'],
    ['tamil', 'Tamil'],
    ['telugu', 'Telugu'],
    ['kannada', 'Kannada'],
    ['malayalam', 'Malayalam'],
    ['sinhala', 'Sinhala'],
    ['thai', 'Thai'],
    ['lao', 'Lao'],
    ['tibetan', 'Tibetan'],
    ['myanmar', 'Myanmar'],
    ['khmer', 'Khmer'],
    ['ethiopic', 'Ethiopic'],
    ['mongolian', 'Mongolian'],
    ['han', 'Han'],
    ['hiragana', 'Hiragana'],
    ['katakana', 'Katakana'],
    ['bopomofo', 'Bopomofo'],
    ['hangul', 'Hangul'],
  ] as const
).map(([id, script]) => [id, new RegExp(`^\\p{Script=${script}}$`, 'u'), new RegExp(`^\\p{Script_Extensions=${script}}$`, 'u')] as const);

const COMMON_OR_INHERITED = /^[\p{Script=Common}\p{Script=Inherited}]$/u;
/** Script_Extensions naming no real script: only Common, or only Inherited. */
const NO_REAL_SCRIPT = /^[\p{Script_Extensions=Common}\p{Script_Extensions=Inherited}]$/u;
const LETTER = /^\p{L}$/u;
const MARK = /^\p{M}$/u;
const DIGIT = /^\p{Nd}$/u;

/**
 * The toggle entries a character belongs to, by its script (or, for a Common or Inherited one, its
 * Script_Extensions): none for a character without a real script (ASCII digits, most marks), "other"
 * for a real script without its own entry.
 */
export function nameScriptsOf(ch: string): string[] {
  if (COMMON_OR_INHERITED.test(ch)) {
    if (NO_REAL_SCRIPT.test(ch)) return [];
    const ids = SCRIPT_TESTS.filter(([, , scx]) => scx.test(ch)).map(([id]) => id);
    return ids.length ? ids : ['other'];
  }
  const own = SCRIPT_TESTS.find(([, sc]) => sc.test(ch));
  return [own ? own[0] : 'other'];
}

/** The live name rules, as the `nameRules` query answers them: which scripts are on. */
export type NameRulesLike = { scripts: readonly { id: string; name: string; enabled: boolean }[] };

/**
 * What Twitch reads as Bits, in any case: one of its cheer words and a number (`name_rules::CHEER_PREFIXES`), or a
 * channel's own cheermote, its prefix with Cheer behind it and a number (`bobrossCheer5000`).
 */
const CHEER_CODE = /(?:^(?:4head|anon|bday|biblethump|bitboss|charity|cheer|cheerwhal|corgo|dansgame|doodlecheer|elegiggle|failfish|frankerz|goal|heyguys|holidaycheer|kappa|kreygasm|mrdestructoid|muxy|notlikethis|party|pjsalt|pride|ripcheer|scoops|seemsgood|shamrock|showlove|streamlabs|swiftrage|trihard|uni|vohiyo)|cheer)\d+$/i;

/**
 * An emote name's problem, or null when it's fine, as the API checks it: 1 to 100 characters;
 * letters of any script, decimal digits, combining marks right after a letter (or after such a
 * mark) and the symbols in `NAME_SYMBOLS`; no Twitch cheer code; and no script staff switched off (`rules`, from
 * `nameRules`; none off when left out). A character with several scripts is refused only when all
 * of them are off.
 */
export function nameProblem(raw: string, rules?: NameRulesLike | null): string | null {
  const name = raw.trim();
  const chars = [...name];
  if (chars.length === 0) return 'Enter a name.';
  if (chars.length > 100) return NAME_LENGTH_MESSAGE;
  let afterLetter = false;
  for (const ch of chars) {
    if (LETTER.test(ch)) {
      if (COMMON_OR_INHERITED.test(ch) && NO_REAL_SCRIPT.test(ch)) return NAME_CHARS_MESSAGE;
      afterLetter = true;
    } else if (MARK.test(ch)) {
      if (!afterLetter) return NAME_CHARS_MESSAGE;
    } else if (DIGIT.test(ch) || NAME_SYMBOLS.includes(ch)) {
      afterLetter = false;
    } else {
      return NAME_CHARS_MESSAGE;
    }
  }
  if (CHEER_CODE.test(name)) return 'Names like Cheer500 send Bits when they are typed in chat. Pick another one.';
  const off = new Map((rules?.scripts ?? []).filter((s) => !s.enabled).map((s) => [s.id, s.name]));
  if (off.size === 0) return null;
  for (const ch of chars) {
    const ids = nameScriptsOf(ch);
    if (ids.length > 0 && ids.every((id) => off.has(id))) return `Names in ${off.get(ids[0])} are switched off for now.`;
  }
  return null;
}

/**
 * A name made from a file's name, for the upload form: no extension, no spaces or other characters
 * a name can't use (the rest joins, "cat jam.gif" is "catjam"), at most 100 characters. Empty
 * when nothing usable is left.
 */
export function nameFromFile(file: string): string {
  const base = file.replace(/\.[^.]+$/, '');
  return [...base.replace(/[^\p{L}\p{M}\p{Nd}_\-.:;!?'()<>=+*&#^~]+/gu, '')].slice(0, 100).join('');
}

/**
 * A tag as the API stores it: trimmed, NFC (one "é" whether typed as one character or as e and an
 * accent), lower case. The API does the same (`text::normalize_tag`).
 */
function normalizeTag(raw: string): string {
  return raw.trim().normalize('NFC').toLowerCase().normalize('NFC');
}

/** Letters, digits, combining marks, - and _: what a tag is made of, as the API checks it. */
const TAG_CHARS = /^[\p{L}\p{N}\p{M}_-]+$/u;

/** Tags from a comma-separated field: trimmed, NFC, lowercased, no duplicates. */
export function parseTags(raw: string): string[] {
  return [...new Set(raw.split(',').map(normalizeTag).filter(Boolean))];
}

/** The tags' problem, or null: at most 10, each 1 to 32 letters, digits, marks, - or _. */
export function tagsProblem(tags: string[]): string | null {
  if (tags.length > TAG_MAX) return `Up to ${TAG_MAX} tags.`;
  const bad = tags.find((t) => [...t].length > TAG_LENGTH || !TAG_CHARS.test(t));
  return bad ? `“${bad}” isn’t a valid tag. Use 1 to 32 letters, numbers, hyphens, or underscores.` : null;
}

/** A file's problem for upload, or null: GIF, PNG, APNG, JPEG, WebP or AVIF, at most 8 MB. */
export function fileProblem(file: Pick<File, 'type' | 'size'> & { name?: string }, maxBytes: number = MAX_UPLOAD_BYTES): string | null {
  const known = UPLOAD_TYPES.includes(file.type) || (!file.type && !!file.name && UPLOAD_EXTENSIONS.test(file.name));
  if (!known) return `${UPLOAD_FORMATS} only.`;
  if (file.size > maxBytes) return `${sizeOver(file.size, maxBytes)}. Limit is ${megabytes(maxBytes)} MB.`;
  return null;
}

/**
 * How far over the cap a file is, in the same one-decimal megabytes the queue row shows (`bytes`),
 * so the row and the message never disagree. A file that rounds to 8 MB itself is "just over".
 */
function sizeOver(size: number, cap: number): string {
  const rounded = Math.round((size / (1024 * 1024)) * 10) / 10;
  return rounded <= cap / (1024 * 1024) ? `File is just over ${megabytes(cap)} MB` : `File is ${rounded.toFixed(1).replace('.', ',')} MB`;
}

/** A byte cap in megabytes, without a trailing zero (8, 12,5). */
export function megabytes(bytes: number): string {
  return String(Math.round((bytes / (1024 * 1024)) * 10) / 10).replace('.', ',');
}

/**
 * A typed tag as the API takes it: trimmed, lower case, no leading #, spaces as -, only letters,
 * digits, - and _, at most 32 characters. '' when nothing is left (the tag field drops it).
 */
export function cleanTag(raw: string): string {
  const t = normalizeTag(raw).replace(/^#+/, '').replace(/\s+/g, '-').replace(/[^\p{L}\p{N}\p{M}_-]/gu, '');
  return [...t].slice(0, TAG_LENGTH).join('');
}

/** About twice as wide as tall or more (1.75:1), as the API's `wide` flag is worked out. */
export function isWide(width: number, height: number): boolean {
  return height > 0 && width >= height * 1.75;
}

/** At most this many files in one upload batch: the API takes 20 uploads an hour per account. */
export const QUEUE_MAX = 20;

/** Two picked files that are the same file (same name, size and date), so a batch doesn't hold it twice. */
export function sameFile(a: Pick<File, 'name' | 'size' | 'lastModified'>, b: Pick<File, 'name' | 'size' | 'lastModified'>): boolean {
  return a.name === b.name && a.size === b.size && a.lastModified === b.lastModified;
}

/**
 * What an upload's refusal means, in words that say what to do. `code` is the API's error code;
 * `message` its own text, kept where it names the limit that was hit.
 */
export function uploadProblem(code: string, message: string, type?: string): string {
  // An API from before AVIF uploads refuses it: the list of formats would name AVIF itself.
  if (code === 'unsupported_format' && type === 'image/avif') return 'AVIF uploads aren’t available yet. Save it as PNG or WebP first.';
  // Too much for memory though within the limits: the list of limits wouldn't say why.
  if (code === 'too_large' && type === 'image/avif' && /memory/.test(message)) return message;
  switch (code) {
    case 'blocked':
      return 'This picture was previously removed, or closely matches one that was, and can’t be uploaded again.';
    case 'too_large':
      return 'File is too large. Limits are 8 MB, 1.000 × 1.000 px, and 1.000 frames.';
    case 'unsupported_format':
      return `Unsupported format. Use ${UPLOAD_FORMATS}.`;
    case 'invalid_image':
      return 'Couldn’t read this file. It may be corrupted; try saving it again.';
    case 'rate_limited':
      return 'You’ve reached the limit of 20 uploads per hour. Try again in an hour.';
    case 'restricted':
      return 'Your account can’t upload right now. Check your notifications for details.';
    case 'signed_out':
      return 'You’re signed out. Sign in to upload.';
    case 'bad_name':
    case 'bad_tag':
    case 'too_many_tags':
    // "You have 20 emotes waiting for review. ...": the API knows the account's own cap.
    case 'too_many_pending':
      return message;
    case 'offline':
      return unreachableMessage();
    case 'unavailable':
      return 'Uploads are temporarily paused. Try again in a minute.';
    default:
      return message || 'Upload failed.';
  }
}
