// Makes the name fonts (docs/adr/0094-name-fonts.md): `node build.mjs`, Node only.
//
// Each comes from Google Fonts with just the characters of a login (A-Z, a-z, 0-9, _). Written
// into the file itself, so no client has to adjust anything:
//   - its size (unitsPerEm), so a name is as tall to the eye in every font: from the top of its
//     tallest letter to the bottom of its lowest, 0.80 of the font size on average over a set of
//     ordinary logins (interface text is 0.76);
//   - one ascent and descent for all, so a line never changes height when a name gets its font;
//   - our own name (most of the licences reserve theirs), with the copyright and licence kept.
import { readFileSync, writeFileSync } from 'node:fs';
import { brotliCompressSync, brotliDecompressSync, constants } from 'node:zlib';

const CHARS = 'ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789_';
/** Share of the font size above and below the baseline, as in the usual interface fonts. */
const ASCENT = 0.97;
const DESCENT = 0.25;
/**
 * id, our name, the font it is, its folder in google/fonts, its size against the original, and
 * room above and below for letters that reach further (a paint only fills the font's own box).
 * The same on both sides keeps the baseline, so a line with a set height stays as it is.
 */
export const FONTS = [
  ['bubble', 'Bubble', 'Titan One', 'titanone', 0.98],
  ['retro', 'Retro', 'Righteous', 'righteous', 0.99],
  ['brush', 'Brush', 'Kaushan Script', 'kaushanscript', 0.84, 0.07],
  ['script', 'Script', 'Pacifico', 'pacifico', 0.77, 0.11],
  ['pixel', 'Pixel', 'Jersey 10', 'jersey10', 1.41],
  ['gothic', 'Gothic', 'Pirata One', 'pirataone', 0.97],
  ['metal', 'Metal', 'Metal Mania', 'metalmania', 0.97],
  ['elegant', 'Elegant', 'Abril Fatface', 'abrilfatface', 0.99],
  ['slab', 'Slab', 'Alfa Slab One', 'alfaslabone', 0.96],
];
// The table names a WOFF2 file has numbers for.
const TAGS =
  'cmap,head,hhea,hmtx,maxp,name,OS/2,post,cvt ,fpgm,glyf,loca,prep,CFF ,VORG,EBDT,EBLC,gasp,hdmx,kern,LTSH,PCLT,VDMX,vhea,vmtx,BASE,GDEF,GPOS,GSUB,EBSC,JSTF,MATH,CBDT,CBLC,COLR,CPAL,SVG ,sbix,acnt,avar,bdat,bloc,bsln,cvar,fdsc,feat,fmtx,fvar,gvar,hsty,just,lcar,mort,morx,opbd,prop,trak,Zapf,Silf,Glat,Gloc,Feat,Sill'.split(',');

function read(file) {
  const count = file.readUInt16BE(12);
  let p = 48;
  const number = () => {
    for (let n = 0; ; ) {
      const byte = file[p++];
      n = n * 128 + (byte & 127);
      if (!(byte & 128)) return n;
    }
  };
  const tables = [];
  for (let i = 0; i < count; i++) {
    const flags = file[p++];
    const tag = (flags & 63) === 63 ? file.toString('latin1', p, (p += 4)) : TAGS[flags & 63];
    const version = flags >> 6;
    const length = number();
    const changed = tag === 'glyf' || tag === 'loca' ? version !== 3 : version !== 0;
    tables.push({ tag, version, length, changed, stored: changed ? number() : length });
  }
  const data = brotliDecompressSync(file.subarray(p, p + file.readUInt32BE(20)));
  let at = 0;
  for (const t of tables) t.data = Buffer.from(data.subarray(at, (at += t.stored)));
  return tables;
}

function write(flavor, tables) {
  const number = (n) => {
    const out = [n & 127];
    while ((n >>>= 7)) out.unshift((n & 127) | 128);
    return Buffer.from(out);
  };
  const directory = tables.map((t) => {
    const known = TAGS.indexOf(t.tag);
    return Buffer.concat([
      Buffer.from([(t.version << 6) | (known < 0 ? 63 : known)]),
      known < 0 ? Buffer.from(t.tag, 'latin1') : Buffer.alloc(0),
      number(t.length),
      t.changed ? number(t.stored) : Buffer.alloc(0),
    ]);
  });
  const data = brotliCompressSync(Buffer.concat(tables.map((t) => t.data)), {
    params: { [constants.BROTLI_PARAM_MODE]: constants.BROTLI_MODE_FONT, [constants.BROTLI_PARAM_QUALITY]: 11 },
  });
  const head = Buffer.alloc(48);
  const body = Buffer.concat([...directory, data]);
  const padding = Buffer.alloc(-(48 + body.length) & 3);
  head.write('wOF2', 'latin1');
  head.writeUInt32BE(flavor, 4);
  head.writeUInt32BE(48 + body.length + padding.length, 8);
  head.writeUInt16BE(tables.length, 12);
  head.writeUInt32BE(tables.reduce((n, t) => n + ((t.length + 3) & ~3), 12 + 16 * tables.length), 16);
  head.writeUInt32BE(data.length, 20);
  head.writeUInt16BE(1, 24);
  return Buffer.concat([head, body, padding]);
}

/** The copyright line, whatever its encoding. */
function copyright(name) {
  const at = name.readUInt16BE(4);
  for (let i = 6; i < 6 + 12 * name.readUInt16BE(2); i += 12) {
    if (name.readUInt16BE(i + 6) !== 0) continue;
    const raw = Buffer.from(name.subarray(at + name.readUInt16BE(i + 10)).subarray(0, name.readUInt16BE(i + 8)));
    return name.readUInt16BE(i) === 1 ? raw.toString('latin1') : raw.swap16().toString('utf16le');
  }
  throw new Error('no copyright');
}

function names(entries) {
  const texts = entries.map(([, text]) => Buffer.from(text, 'utf16le').swap16());
  const head = Buffer.alloc(6 + 12 * entries.length);
  head.writeUInt16BE(entries.length, 2);
  head.writeUInt16BE(head.length, 4);
  let at = 0;
  entries.forEach(([id], i) => {
    [3, 1, 0x409, id, texts[i].length, at].forEach((v, k) => head.writeUInt16BE(v, 6 + 12 * i + 2 * k));
    at += texts[i].length;
  });
  return Buffer.concat([head, ...texts]);
}

function ours(file, id, title, scale, room = 0) {
  // VDMX holds line heights for the old size.
  const tables = read(file).filter((t) => t.tag !== 'VDMX');
  const table = (tag) => tables.find((t) => t.tag === tag).data;
  const em = Math.round(table('head').readUInt16BE(18) / scale);
  const [up, down] = [Math.round((ASCENT + room) * em), Math.round((DESCENT + room) * em)];
  table('head').writeUInt16BE(em, 18);
  table('hhea').writeInt16BE(up, 4);
  table('hhea').writeInt16BE(-down, 6);
  table('hhea').writeInt16BE(0, 8);
  const os2 = table('OS/2');
  os2.writeInt16BE(up, 68);
  os2.writeInt16BE(-down, 70);
  os2.writeInt16BE(0, 72);
  os2.writeUInt16BE(up, 74);
  os2.writeUInt16BE(down, 76);
  const name = tables.find((t) => t.tag === 'name');
  name.data = names([
    [0, copyright(name.data)],
    [1, `cyex ${title}`],
    [2, 'Regular'],
    [3, `cyex.tv:${id}`],
    [4, `cyex ${title}`],
    [5, 'Version 1.000'],
    [6, `cyex-${title}`],
    [13, 'This Font Software is licensed under the SIL Open Font License, Version 1.1.'],
    [14, 'https://openfontlicense.org'],
  ]);
  name.length = name.stored = name.data.length;
  return write(file.readUInt32BE(4), tables);
}

const get = async (url, headers) => {
  const res = await fetch(url, { headers });
  if (!res.ok) throw new Error(`${res.status} ${url}`);
  return Buffer.from(await res.arrayBuffer());
};
const here = (path) => new URL(path, import.meta.url);
// The CSS names a WOFF2 file only for a browser that reads them.
const agent = { 'user-agent': 'Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140.0.0.0 Safari/537.36' };
const from = process.argv[2]; // A folder with the files already fetched, `<folder>.woff2` each.
await Promise.all(
  FONTS.map(async ([id, title, family, folder, scale, room]) => {
    let file;
    if (from) file = readFileSync(`${from}/${folder}.woff2`);
    else {
      const css = await get(`https://fonts.googleapis.com/css2?family=${family.replaceAll(' ', '+')}&text=${CHARS}`, agent);
      file = await get(/url\((https:[^)]+)\)/.exec(css.toString())[1]);
      writeFileSync(here(`licences/${id}.txt`), await get(`https://raw.githubusercontent.com/google/fonts/main/ofl/${folder}/OFL.txt`));
    }
    const out = ours(file, id, title, scale, room);
    writeFileSync(here(`${id}.woff2`), out);
    console.log(`${id} ${out.length}`);
  }),
);
