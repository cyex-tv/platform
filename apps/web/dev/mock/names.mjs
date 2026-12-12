// Mock API: emote name rules. As the API: nameRules is public (`updatedBy` only for staff, the
// mock's ADMIN), setNameScripts needs ADMIN (names.settings), refuses unknown script ids and
// switching every script off (bad_name_scripts), and keeps the list until the mock restarts.
// `nameRuleProblem` checks a new name the way the API does (length, characters, switched-off
// scripts), for the mock's adds and renames.
import { ME_SUMMARY } from './config.mjs';
// The API's error shape (as sets.mjs), here so this file imports nothing that imports it back.
const err = (message, code) => ({ data: null, errors: [{ message, extensions: { code } }] });

/** The scripts staff can switch, in the API's order, with the Unicode script each stands for. */
export const NAME_SCRIPTS = Object.freeze([
  ['latin', 'Latin', 'Aa Ñ ß', 'Latin'],
  ['cyrillic', 'Cyrillic', 'Жж Яя', 'Cyrillic'],
  ['greek', 'Greek', 'Ωω Λλ', 'Greek'],
  ['armenian', 'Armenian', 'Աա Բբ', 'Armenian'],
  ['georgian', 'Georgian', 'ა ბ გ', 'Georgian'],
  ['hebrew', 'Hebrew', 'א ב ג', 'Hebrew'],
  ['arabic', 'Arabic', 'ا ب ج', 'Arabic'],
  ['syriac', 'Syriac', 'ܐ ܒ ܓ', 'Syriac'],
  ['thaana', 'Thaana', 'ހ ށ ނ', 'Thaana'],
  ['devanagari', 'Devanagari', 'अ आ क', 'Devanagari'],
  ['bengali', 'Bengali', 'অ আ ক', 'Bengali'],
  ['gurmukhi', 'Gurmukhi', 'ਅ ਆ ਕ', 'Gurmukhi'],
  ['gujarati', 'Gujarati', 'અ આ ક', 'Gujarati'],
  ['oriya', 'Odia', 'ଅ ଆ କ', 'Oriya'],
  ['tamil', 'Tamil', 'அ ஆ க', 'Tamil'],
  ['telugu', 'Telugu', 'అ ఆ క', 'Telugu'],
  ['kannada', 'Kannada', 'ಅ ಆ ಕ', 'Kannada'],
  ['malayalam', 'Malayalam', 'അ ആ ക', 'Malayalam'],
  ['sinhala', 'Sinhala', 'අ ආ ක', 'Sinhala'],
  ['thai', 'Thai', 'ก ข ค', 'Thai'],
  ['lao', 'Lao', 'ກ ຂ ຄ', 'Lao'],
  ['tibetan', 'Tibetan', 'ཀ ཁ ག', 'Tibetan'],
  ['myanmar', 'Myanmar', 'က ခ ဂ', 'Myanmar'],
  ['khmer', 'Khmer', 'ក ខ គ', 'Khmer'],
  ['ethiopic', 'Ethiopic', 'ሀ ለ ሐ', 'Ethiopic'],
  ['mongolian', 'Mongolian', 'ᠠ ᠡ ᠢ', 'Mongolian'],
  ['han', 'Han (Chinese)', '汉 字 漢', 'Han'],
  ['hiragana', 'Hiragana', 'あ い う', 'Hiragana'],
  ['katakana', 'Katakana', 'ア イ ウ', 'Katakana'],
  ['bopomofo', 'Bopomofo', 'ㄅ ㄆ ㄇ', 'Bopomofo'],
  ['hangul', 'Hangul (Korean)', '한 글 ㄱ', 'Hangul'],
  ['other', 'Other scripts', 'ᏣᎳᎩ ᐃᓄ', null],
]);
export const NAME_SYMBOLS = "_-.:;!?'()<>=+*&#^~";

const IDS = NAME_SCRIPTS.map(([id]) => id);
/** Ids switched off now. */
const blocked = new Set();
let updatedAt = null;
let updatedBy = null;

/** Puts every script back on (between mock tests). */
export function resetNameRules() {
  blocked.clear();
  updatedAt = null;
  updatedBy = null;
}

const out = (admin) => ({
  scripts: NAME_SCRIPTS.map(([id, name, sample]) => ({ id, name, sample, enabled: !blocked.has(id) })),
  symbols: NAME_SYMBOLS,
  updatedAt,
  updatedBy: admin && updatedBy ? { ...updatedBy } : null,
});

const TESTS = NAME_SCRIPTS.filter(([, , , script]) => script).map(([id, , , script]) => [id, new RegExp(`^\\p{Script=${script}}$`, 'u'), new RegExp(`^\\p{Script_Extensions=${script}}$`, 'u')]);
const COMMON = /^[\p{Script=Common}\p{Script=Inherited}]$/u;
const NO_SCRIPT = /^[\p{Script_Extensions=Common}\p{Script_Extensions=Inherited}]$/u;

function scriptsOf(ch) {
  if (COMMON.test(ch)) {
    if (NO_SCRIPT.test(ch)) return [];
    const ids = TESTS.filter(([, , scx]) => scx.test(ch)).map(([id]) => id);
    return ids.length ? ids : ['other'];
  }
  const own = TESTS.find(([, sc]) => sc.test(ch));
  return [own ? own[0] : 'other'];
}

/** A new emote name's problem as the API words it, or null. */
export function nameRuleProblem(raw) {
  const chars = [...String(raw ?? '').trim()];
  if (chars.length < 1 || chars.length > 100) return { code: 'bad_name', message: 'Emote names must be 1 to 100 characters.' };
  const bad = { code: 'bad_name', message: `Names can use letters, digits and ${[...NAME_SYMBOLS].join(' ')}.` };
  let afterLetter = false;
  for (const ch of chars) {
    if (/^\p{L}$/u.test(ch)) {
      if (COMMON.test(ch) && NO_SCRIPT.test(ch)) return bad;
      afterLetter = true;
    } else if (/^\p{M}$/u.test(ch)) {
      if (!afterLetter) return bad;
    } else if (/^\p{Nd}$/u.test(ch) || NAME_SYMBOLS.includes(ch)) afterLetter = false;
    else return bad;
  }
  for (const ch of chars) {
    const ids = scriptsOf(ch);
    if (ids.length && ids.every((id) => blocked.has(id))) {
      const name = NAME_SCRIPTS.find(([id]) => id === ids[0])[1];
      return { code: 'name_script_off', message: `Names in ${name} are switched off for now.` };
    }
  }
  return null;
}

export function namesAnswer(q, v, session, admin) {
  const field = (name) => new RegExp(`\\b${name}\\b`).test(q);
  const data = {};
  if (field('nameRules')) data.nameRules = out(session && admin);
  if (field('setNameScripts')) {
    if (!session) return err('Sign in to use this.', 'signed_out');
    if (!admin) return err('Requires names.settings.', 'forbidden');
    const list = Array.isArray(v.blocked) ? v.blocked : [];
    const unknown = list.find((id) => !IDS.includes(id));
    if (unknown !== undefined) return err(`Unknown script: ${unknown}.`, 'bad_name_scripts');
    if (new Set(list).size >= IDS.length) return err('At least one script has to stay on.', 'bad_name_scripts');
    const next = new Set(list);
    if (next.size !== blocked.size || [...next].some((id) => !blocked.has(id))) {
      blocked.clear();
      for (const id of next) blocked.add(id);
      updatedAt = new Date().toISOString();
      updatedBy = { id: ME_SUMMARY.id, displayName: ME_SUMMARY.displayName, avatar: ME_SUMMARY.avatar ?? null };
    }
    data.setNameScripts = out(true);
  }
  return Object.keys(data).length ? { data } : null;
}
