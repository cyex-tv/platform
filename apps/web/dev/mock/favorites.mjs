// Mock API: favorite emotes, with the API's limits and error codes. Kept in memory per mock run.
import { IDENTITIES } from './account.mjs';
import { ME_ID } from './config.mjs';
import { err } from './sets.mjs';

// Our own emote ids are numbers; other services' ids are taken as they are.
const KEY = /^(cyextv:[0-9]{1,64}|(7tv|bttv|ffz|twitch|kick):[A-Za-z0-9_-]{1,64})$/;
const LIMIT = 1000;
const PER_CALL = 200;
let keys = [];
let version = 0;

const answer = () => ({ keys: [...keys], version, limit: LIMIT, accountId: ME_ID, accountName: IDENTITIES[0].login });

function change(add, remove) {
  if (add.length > PER_CALL || remove.length > PER_CALL) return err('Change at most 200 favorites at once.', 'too_many_keys');
  const gone = new Set(remove);
  if ([...add, ...remove].some((k) => !KEY.test(k)) || add.some((k) => gone.has(k)))
    return err('That isn’t a list of favorite emotes.', 'bad_favorites');
  const next = keys.filter((k) => !gone.has(k));
  const have = new Set(next);
  const fresh = [...new Set(add)].filter((k) => !have.has(k));
  if (next.length + fresh.length > LIMIT) return err('You can have up to 1.000 favorites.', 'favorites_full');
  if (fresh.length || next.length !== keys.length) {
    keys = [...next, ...fresh];
    version++;
  }
  return { data: { changeFavoriteEmotes: answer() } };
}

// Null when the request is about something else.
export function favoritesAnswer(q, v, session) {
  const changing = /\bchangeFavoriteEmotes\b/.test(q);
  if (!changing && !/\bmyFavoriteEmotes\b/.test(q)) return null;
  if (!session) return err('Sign in to use this.', 'signed_out');
  return changing ? change(v.add ?? [], v.remove ?? []) : { data: { myFavoriteEmotes: answer() } };
}
