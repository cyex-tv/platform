import { describe, expect, it } from 'vitest';
import { MAX_UPLOAD_BYTES, NAME_CHARS_MESSAGE, NAME_LENGTH_MESSAGE, cleanTag, fileProblem, isWide, nameFromFile, nameProblem, nameScriptsOf, parseTags, tagsProblem } from './rules';
import { addTags } from './components/tag-input';

describe('rules', () => {
  it('checks names like the API', () => {
    expect(nameProblem('catJAM')).toBeNull();
    expect(nameProblem('  ')).toBe('Enter a name.');
    expect(nameProblem('two words')).toBe(NAME_CHARS_MESSAGE);
    expect(nameProblem('x'.repeat(101))).toBe(NAME_LENGTH_MESSAGE);
    expect(nameProblem('ぽ'.repeat(100))).toBeNull();
    expect(NAME_CHARS_MESSAGE).toBe("Names can use letters, digits and _ - . : ; ! ? ' ( ) < > = + * & # ^ ~.");
  });

  it('takes letters of every script, digits of any script and the listed symbols', () => {
    const samples: Record<string, string> = {
      latin: 'AaÑß', cyrillic: 'ЖжЯя', greek: 'Ωω', armenian: 'Աա', georgian: 'ქართ', hebrew: 'שלום', arabic: 'ابج',
      syriac: 'ܐܒ', thaana: 'ދިވެ', devanagari: 'नमस्ते', bengali: 'বাংলা', gurmukhi: 'ਪੰਜਾਬੀ', gujarati: 'ગુજરાતી',
      oriya: 'ଓଡ଼ିଆ', tamil: 'தமிழ்', telugu: 'తెలుగు', kannada: 'ಕನ್ನಡ', malayalam: 'മലയാളം', sinhala: 'සිංහල',
      thai: 'ไทย', lao: 'ລາວ', tibetan: 'བོད', myanmar: 'မြန်မာ', khmer: 'ខ្មែរ', ethiopic: 'አማርኛ', mongolian: 'ᠮᠣᠩ',
      han: '汉字漢', hiragana: 'ひらがな', katakana: 'カタカナ', bopomofo: 'ㄅㄆ', hangul: '한국어', other: 'ᏣᎳᎩᐃᓄ',
    };
    for (const [id, text] of Object.entries(samples)) {
      expect(nameProblem(text), id).toBeNull();
      expect(nameScriptsOf([...text][0]), id).toEqual([id]);
    }
    expect(nameProblem("a_-.:;!?'()<>=+*&#^~1")).toBeNull();
    expect(nameProblem('٣٤٥')).toBeNull();
    expect(nameProblem('catJAM汉Жж')).toBeNull();
  });

  it('refuses emoji, other symbols, spaces and hidden characters', () => {
    for (const bad of ['cat😀', '❤', 'a b', 'a\u00a0b', 'a\u200bb', 'a\u200db', 'a\u0007', 'a$', 'a@b', 'a/b', 'a,b', 'a"b', 'a%', '©', 'a|b', 'aʹ', '½']) {
      expect(nameProblem(bad), JSON.stringify(bad)).toBe(NAME_CHARS_MESSAGE);
    }
  });

  it('refuses a Twitch cheer code: one of its words and a number', () => {
    for (const bad of ['Cheer500', 'cheer1', 'KAPPA100', '4Head25', 'uni7', 'cheerwhal10']) expect(nameProblem(bad), bad).toMatch(/send Bits/);
    for (const fine of ['Cheer', 'cheerful2', 'cheer500x', 'cheering500', 'Pepe123', 'myKappa100', '500', 'cheer-500']) expect(nameProblem(fine), fine).toBeNull();
  });

  it('refuses a channel’s own cheer code: its prefix, Cheer and a number', () => {
    for (const bad of ['bobrossCheer5000', 'BOBROSSCHEER1', 'my_cheer500', '7tvcheer100']) expect(nameProblem(bad), bad).toMatch(/send Bits/);
    for (const fine of ['bobrossCheer', 'bobrossCheers5', 'bobross5000']) expect(nameProblem(fine), fine).toBeNull();
  });

  it('takes combining marks only after a letter', () => {
    expect(nameProblem('e\u0301')).toBeNull();
    expect(nameProblem('e\u0301\u0302')).toBeNull();
    expect(nameProblem('\u0301e')).toBe(NAME_CHARS_MESSAGE);
    expect(nameProblem('1\u0301')).toBe(NAME_CHARS_MESSAGE);
    expect(nameProblem('_\u0301')).toBe(NAME_CHARS_MESSAGE);
  });

  it('refuses scripts staff switched off, checking length and characters first', () => {
    const rules = {
      scripts: [
        { id: 'latin', name: 'Latin', enabled: true },
        { id: 'arabic', name: 'Arabic', enabled: false },
        { id: 'hiragana', name: 'Hiragana', enabled: false },
        { id: 'katakana', name: 'Katakana', enabled: true },
        { id: 'other', name: 'Other scripts', enabled: false },
      ],
    };
    expect(nameProblem('ابج', rules)).toBe('Names in Arabic are switched off for now.');
    expect(nameProblem('ok٣', rules)).toBe('Names in Arabic are switched off for now.');
    expect(nameProblem('ᏣᎳᎩ', rules)).toBe('Names in Other scripts are switched off for now.');
    expect(nameProblem('ok123', rules)).toBeNull();
    expect(nameProblem('ا😀', rules)).toBe(NAME_CHARS_MESSAGE);
    expect(nameProblem('ا'.repeat(101), rules)).toBe(NAME_LENGTH_MESSAGE);
    // The long vowel mark is both Hiragana and Katakana: off only when both are.
    expect(nameScriptsOf('ー')).toEqual(['hiragana', 'katakana']);
    expect(nameProblem('ー', rules)).toBeNull();
    const bothOff = { scripts: rules.scripts.map((s) => (s.id === 'katakana' ? { ...s, enabled: false } : s)) };
    expect(nameProblem('ー', bothOff)).toBe('Names in Hiragana are switched off for now.');
  });

  it('makes a name from a file name', () => {
    expect(nameFromFile('catJAM.gif')).toBe('catJAM');
    expect(nameFromFile('cat jam\t2.final.webp')).toBe('catjam2.final');
    expect(nameFromFile('cat 😀 jam$.png')).toBe('catjam');
    expect(nameFromFile('.png')).toBe('');
    expect(nameProblem(nameFromFile(`${'x'.repeat(140)}.png`))).toBeNull();
  });

  it('parses and checks tags', () => {
    expect(parseTags(' Pog, funny ,,cat,pog ')).toEqual(['pog', 'funny', 'cat']);
    expect(tagsProblem(['ok', 'fine-tag', 'snake_case'])).toBeNull();
    expect(tagsProblem(['no spaces'])).toContain('isn’t a valid tag');
    expect(tagsProblem(Array.from({ length: 11 }, (_, i) => `t${i}`))).toBe('Up to 10 tags.');
  });

  it('checks files: the types the API decodes, up to 8 MB', () => {
    for (const type of ['image/png', 'image/apng', 'image/gif', 'image/webp', 'image/avif', 'image/jpeg']) expect(fileProblem({ type, size: 1000 })).toBeNull();
    expect(fileProblem({ type: '', size: 1000, name: 'x.AVIF' })).toBeNull();
    expect(fileProblem({ type: 'image/svg+xml', size: 1000 })).toBe('GIF, PNG, APNG, JPEG, WebP or AVIF only.');
    expect(fileProblem({ type: 'image/gif', size: 6 * 1024 * 1024 })).toBeNull();
    expect(fileProblem({ type: 'image/gif', size: MAX_UPLOAD_BYTES })).toBeNull();
    expect(fileProblem({ type: 'image/gif', size: MAX_UPLOAD_BYTES + 1 })).toBe('File is just over 8 MB. Limit is 8 MB.'); // the row says 8 MB (format.bytes), so never "8,1"
    expect(fileProblem({ type: 'image/gif', size: 8.3 * 1024 * 1024 })).toBe('File is 8,3 MB. Limit is 8 MB.');
    expect(fileProblem({ type: 'image/webp', size: 9.25 * 1024 * 1024 })).toBe('File is 9,3 MB. Limit is 8 MB.');
    // No type from the browser: the extension decides.
    expect(fileProblem({ type: '', size: 10, name: 'catJAM.APNG' })).toBeNull();
    expect(fileProblem({ type: '', size: 10, name: 'notes.txt' })).toBe('GIF, PNG, APNG, JPEG, WebP or AVIF only.');
  });

  it('cleans typed tags into what the API takes', () => {
    expect(cleanTag('  #Pog ')).toBe('pog');
    expect(cleanTag('pepe the frog')).toBe('pepe-the-frog');
    expect(cleanTag('w!ow?')).toBe('wow');
    expect(cleanTag('!!!')).toBe('');
    expect(cleanTag('猫ダンス')).toBe('猫ダンス');
    // NFC on both sides, as the API: a decomposed "café" is the composed one, and combining
    // marks without a composed form stay (the API takes \p{M} too).
    expect(cleanTag('CAFÉ')).toBe('café');
    expect(cleanTag('q́')).toBe('q́');
    expect(cleanTag('नमस्ते')).toBe('नमस्ते');
    expect(parseTags('café, café')).toEqual(['café']);
    expect(tagsProblem(['q́', 'नमस्ते'])).toBeNull();
    expect([...cleanTag('x'.repeat(40))]).toHaveLength(32);
    // Every cleaned tag passes the API's check.
    for (const raw of ['Ab C', '#_x-', 'ü ß', 'a'.repeat(50)]) expect(tagsProblem([cleanTag(raw)])).toBeNull();
    // With the tag field's rules: deduped after cleaning, at most 10.
    const r = addTags(['pog'], 'POG, #cat, cat ,dog', { clean: cleanTag, max: 3 });
    expect(r.tags).toEqual(['pog', 'cat', 'dog'].slice(0, 3));
    expect(r.repeated).toEqual(['pog', 'cat']);
    const full = addTags(Array.from({ length: 10 }, (_, i) => `t${i}`), 'one more', { clean: cleanTag, max: 10 });
    expect(full.over).toEqual(['one-more']);
  });

  it('knows a wide emote as the API does (1.75:1 or wider)', () => {
    expect(isWide(175, 100)).toBe(true);
    expect(isWide(174, 100)).toBe(false);
    expect(isWide(112, 32)).toBe(true);
    expect(isWide(32, 32)).toBe(false);
    expect(isWide(10, 0)).toBe(false);
  });
});

describe('upload batches', () => {
  it('knows the same file picked twice', async () => {
    const { sameFile } = await import('./rules');
    const a = { name: 'cat.png', size: 10, lastModified: 1 };
    expect(sameFile(a, { ...a })).toBe(true);
    expect(sameFile(a, { ...a, size: 11 })).toBe(false);
    expect(sameFile(a, { ...a, name: 'dog.png' })).toBe(false);
  });

  it('explains every refusal the API names, and keeps its own words for names and tags', async () => {
    const { uploadProblem } = await import('./rules');
    expect(uploadProblem('blocked', 'x')).toMatch(/previously removed/);
    expect(uploadProblem('too_large', 'The file is over 8 MB, the most an upload can be.')).toMatch(/8 MB, 1\.000 × 1\.000 px/);
    expect(uploadProblem('unsupported_format', 'x')).toMatch(/GIF, PNG, APNG, JPEG, WebP or AVIF/);
    // An API from before AVIF uploads.
    expect(uploadProblem('unsupported_format', 'x', 'image/avif')).toMatch(/^AVIF uploads aren’t available yet/);
    expect(uploadProblem('rate_limited', 'x')).toMatch(/20 uploads/);
    expect(uploadProblem('bad_name', 'Names have no spaces.')).toBe('Names have no spaces.');
    expect(uploadProblem('something_new', 'As the API said.')).toBe('As the API said.');
    expect(uploadProblem('something_new', '')).toBe('Upload failed.');
  });
});

describe('a file against the account’s own cap', () => {
  it('uses the cap the API gave', () => {
    const type = 'image/gif';
    expect(fileProblem({ type, size: 3 * 1024 * 1024 }, 2 * 1024 * 1024)).toBe('File is 3,0 MB. Limit is 2 MB.');
    expect(fileProblem({ type, size: 2 * 1024 * 1024 }, 2 * 1024 * 1024)).toBeNull();
    expect(fileProblem({ type, size: 9 * 1024 * 1024 }, 12.5 * 1024 * 1024)).toBeNull();
    expect(fileProblem({ type, size: 13 * 1024 * 1024 }, 12.5 * 1024 * 1024)).toBe('File is 13,0 MB. Limit is 12,5 MB.');
  });
});
