// Mock API: cyex deck cosmetics on cyex.tv (ADR 0064). See ../mock-api.mjs.
// SAMPLE DATA ONLY: three made-up one-time deck badges drawn with the mock's neutral sample badge
// pictures (./cosmetics.mjs BADGE_ART), a pick per Twitch ID, and cyex Plus as status. The real API
// asks cyex-api's partner endpoints; this never calls anything.
// MOCK_DECK switches the state: unset = sample badges; `off` = not set up (the deck side is hidden);
// `down` = cyex deck can't be reached; `empty` = no deck badges yet; `plus` = cyex Plus active too.
import { BASE } from './config.mjs';
import { IDENTITIES } from './account.mjs';
import { err } from './sets.mjs';

const MODE = (process.env.MOCK_DECK ?? '').trim();
const SIZES = [['1x', 18], ['2x', 36], ['4x', 72], ['128', 128], ['256', 256]];
const pictures = (key) => SIZES.map(([stem, size]) => ({ size, url: `${BASE}/cosmetics/badges/${key}/${stem}.webp` }));
const SAMPLES = [
  { id: 'founder', title: 'cyex sample founder', number: 37, animated: false, images: pictures('sample-crest'), animatedImages: [] },
  { id: 'supporter', title: 'Sample prism', number: null, animated: false, images: pictures('sample-ring'), animatedImages: [] },
  { id: 'spark', title: 'Sample spark', number: null, animated: false, images: pictures('sample-shield'), animatedImages: [] },
];
/** The pick per Twitch ID: a user who never picked shows their first owned badge (spec). */
const PICKS = new Map();
const UNREACHABLE = () => err("cyex deck can't be reached right now.", 'unavailable');

function cosmeticsOf(twitchId) {
  const badges = MODE === 'empty' ? [] : SAMPLES;
  const picked = PICKS.has(twitchId) ? PICKS.get(twitchId) : (badges[0]?.id ?? null);
  const plusOn = MODE === 'plus';
  const plus = { active: plusOn, status: plusOn ? 'approved' : 'none', shown: true, live: plusOn ? pictures('sample-star').slice(0, 3) : [] };
  return { available: true, twitchId, badges, picked, shown: [...(picked ? [picked] : []), ...(plus.live.length && plus.shown ? ['custom'] : [])], plus };
}

const empty = (available) => ({ available, twitchId: null, badges: [], picked: null, shown: [], plus: { active: false, status: 'none', shown: false, live: [] } });
const linked = (id) => IDENTITIES.some((i) => i.platform === 'TWITCH' && i.platformUserId === id);
const notLinked = () => err("That Twitch account isn't linked to your cyex.tv account.", 'forbidden');

export function signedInDeck(op, body, v) {
  if (op === 'MyDeckCosmetics') {
    if (MODE === 'off') return { data: { myDeckCosmetics: empty(false) } };
    const id = v.twitchId == null ? '' : String(v.twitchId).trim();
    if (!id) return { data: { myDeckCosmetics: empty(true) } };
    if (!linked(id)) return notLinked();
    if (MODE === 'down') return UNREACHABLE();
    return { data: { myDeckCosmetics: cosmeticsOf(id) } };
  }
  if (op === 'PickDeckBadge') {
    if (MODE === 'off' || MODE === 'down') return UNREACHABLE();
    const id = String(v.twitchId ?? '').trim();
    if (!linked(id)) return notLinked();
    const badge = v.badge == null || v.badge === '' ? null : String(v.badge);
    const owned = MODE === 'empty' ? [] : SAMPLES;
    if (badge !== null && !owned.some((b) => b.id === badge)) return err("You don't have that badge.", 'deck_refused');
    PICKS.set(id, badge);
    return { data: { pickDeckBadge: cosmeticsOf(id) } };
  }
  return null;
}
