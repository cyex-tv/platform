// Mock API: config. See ../mock-api.mjs.
import { existsSync, readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';


export const PORT = Number(process.env.PORT ?? 8787);
export const ORIGIN = process.env.SITE_ORIGIN ?? 'http://localhost:5173';
// Image URLs name the host the mock listens on (MOCK_HOST, default localhost). A listen-on-all
// address (`::`, `0.0.0.0`) is not a host to link to, so those say localhost; an IPv6 one is bracketed.
export function hostForUrls(host) {
  if (!host || host === '::' || host === '0.0.0.0') return 'localhost';
  return host.includes(':') && !host.startsWith('[') ? `[${host}]` : host;
}
export const BASE = `http://${hostForUrls(process.env.MOCK_HOST)}:${PORT}`;
export const OPEN_ENV = process.env.MOCK_OPEN === '1';
export const ADMIN_ENV = process.env.MOCK_ADMIN === '1' || OPEN_ENV;
export const FACES = process.env.MOCK_FACES === '1';
// MOCK_PADDLE=1: checkout leaves orders PENDING with a client token (for Paddle.js, or a stand-in for it in tests).
export const PADDLE_MOCK = process.env.MOCK_PADDLE === '1';
// MOCK_PROVIDER=polar|stripe|paddle (default polar): which provider checkouts claim to go through. The mock never
// opens a real payment page: with MOCK_PADDLE=1 the order waits for payment and turns PAID after the delay.
export const PAYMENT_PROVIDER = ['paddle', 'stripe'].includes(process.env.MOCK_PROVIDER) ? process.env.MOCK_PROVIDER : 'polar';
/** Subscriptions, gifts, trials and carts: never Paddle. The page doesn't exist at the provider; going back is the point. */
export const PLAN_PROVIDER = PAYMENT_PROVIDER === 'stripe' ? 'stripe' : 'polar';
export const PAY_PAGE = PLAN_PROVIDER === 'stripe' ? 'https://checkout.stripe.com/c/pay/mock' : 'https://buy.polar.sh/polar_c_mock';
export const PADDLE_DELAY = Number(process.env.MOCK_PADDLE_DELAY ?? 5000);

// MOCK_HELP=1: the scene of the help pictures (dev/e2e/help-pictures.mjs). The signed-in account is seryxx,
// everyone else is cyexbot, the emotes are real ones from cyex.tv, and nobody wears a paint.
export const HELP = process.env.MOCK_HELP === '1';
const HELP_AVATARS = ['08b8e61f-8317-4639-8d37-81bfee0825a5', '14d783e5-f43f-4955-a279-a4b04505e320']
  .map((id) => `https://static-cdn.jtvnw.net/jtv_user_pictures/${id}-profile_image-300x300.png`);
/** The scene's names in an answer's text: the sample logins written into the other files. */
export const helpNames = (json) => (HELP ? json
  .replace(/lumenfox_kick|LumenFoxKick|lumen[_. ]?fox/gi, 'seryxx')
  .replace(/quietoak_live|quietoak|nora_byte|sunnyfern|pixelmoth|sipteaTV|byteNod|foxlook|moonhi|mossgate|kiwi_rae|tidalwren|emberlynx|sleepyhollis|orbit_jules/gi, 'cyexbot') : json);

export const ME_ID = '01JD8X0000000000000000MEME';
const OWNER_DEFS = [
  ['lumen_fox', ME_ID], ['quietoak', '01JD8X0000000000000000OAK1'], ['nora_byte', '01JD8X0000000000000000NORA'],
  ['pixelmoth'], ['byteNod'], ['sunnyfern'], ['mossgate'], ['kiwi_rae'], ['tidalwren'], ['emberlynx'], ['sleepyhollis'], ['orbit_jules'],
];
export const OWNERS = OWNER_DEFS.map(([displayName, id], n) => ({
  id: id ?? `01JD8X0000000000000000U${String(n).padStart(3, '0')}`, displayName, avatar: `${BASE}/avatars/${n}.svg`,
}));
// MOCK_LONG=1: a very long name and an unbreakable one, to look at how names and role chips wrap.
if (process.env.MOCK_LONG === '1') {
  OWNERS[1].displayName = 'Quietoak the Wandering Bard of the Northern Reaches and Keeper of Many Small Emotes';
  OWNERS[2].displayName = 'N'.repeat(60);
}
if (HELP) OWNERS.forEach((o, n) => Object.assign(o, { displayName: n ? 'cyexbot' : 'seryxx', avatar: HELP_AVATARS[n ? 1 : 0] }));
export const ME_SUMMARY = OWNERS[0];
export const OTHERS = OWNERS.slice(1);

// Real chat linked to the mock, for the extension's local beta (see ./extension.mjs): numeric ids
// from the environment or the gitignored apps/web/dev/.env.mock.
const FILE = join(dirname(fileURLToPath(import.meta.url)), '..', '.env.mock');
const fileEnv = existsSync(FILE)
  ? Object.fromEntries(readFileSync(FILE, 'utf8').split(/\r?\n/).map((l) => l.trim()).filter((l) => l && !l.startsWith('#') && l.includes('='))
      .map((l) => [l.slice(0, l.indexOf('=')).trim(), l.slice(l.indexOf('=') + 1).trim()]))
  : {};

function idOf(name) {
  const v = (process.env[name] ?? fileEnv[name] ?? '').trim();
  if (!v) return null;
  if (!/^\d{1,20}$/.test(v)) throw new Error(`${name} must be a numeric platform id, not "${v}"`);
  return v;
}

/** The real channel and chatter ids linked to the mock, per platform. */
export const LINKED = {
  TWITCH: { channel: idOf('MOCK_TWITCH_CHANNEL'), user: idOf('MOCK_TWITCH_USER') },
  KICK: { channel: idOf('MOCK_KICK_CHANNEL'), user: idOf('MOCK_KICK_USER') },
};

/** The mock account behind a linked chatter id, else undefined. */
export const linkedChatter = (platform, id) => (LINKED[platform]?.user === id ? ME_ID : undefined);
