// Mock API: an account found by a platform user ID (ADR 0084): GET /v1/users/{platform}/{id} and
// POST /v1/users/lookup. Only the mock account has ids: its linked ones, and the chatter ids the mock is linked
// to real chat with (see extension.mjs). Its twitch or kick id shows only when it is the one asked, Discord's
// always; a blocked account is hidden, as on the profile.
import { ME_ID } from './config.mjs';
import { CHANNELS, myIdentities } from './account.mjs';
import { accountProfile, connectionOwner } from './people.mjs';
import { shown } from './cosmetics.mjs';
import { SETS } from './set-data.mjs';
import { SHARED_SETS } from './editors.mjs';

const PERSONAL_FALLBACK = '01JD8XSET00000000000PERSNL';

function userOf(platform, id) {
  if (!connectionOwner(platform, id)) return null;
  const profile = accountProfile(ME_ID);
  if (!profile) return null;
  const channel = (p) => CHANNELS.find((c) => c.platform === p && c.account.id === ME_ID)?.activeSetId ?? null;
  const picked = shown(ME_ID);
  const personal = [...SETS, ...SHARED_SETS].find((s) => s.kind === 'PERSONAL' && s.owner?.id === ME_ID)?.id ?? PERSONAL_FALLBACK;
  return {
    account: { id: profile.account.id, displayName: profile.account.displayName, avatar: profile.account.avatar ?? null }, createdAt: profile.createdAt,
    connections: myIdentities().map((i) => ({ platform: i.platform.toLowerCase(), login: i.login, displayName: i.displayName,
      platformUserId: i.platform === 'DISCORD' || (i.platform === platform && i.platformUserId === id) ? i.platformUserId : null }))
      .sort((a, b) => (b.platform === platform.toLowerCase()) - (a.platform === platform.toLowerCase())),
    roles: profile.roles, badgeId: picked.badgeId, paintId: picked.paintId,
    sets: { twitch_set_id: channel('TWITCH'), kick_set_id: channel('KICK'), personal_set_id: personal },
  };
}

/** Answers the user lookups; null when the request isn't one. @returns {{ status: number, body: unknown } | null} */
export function userRead(method, pathname, body) {
  if (method === 'POST' && pathname === '/v1/users/lookup') {
    const users = Array.isArray(body?.users) ? body.users : null;
    if (!users || !users.every((u) => ['twitch', 'kick', 'discord'].includes(u?.platform) && typeof u?.id === 'string'))
      return { status: 400, body: { error: 'bad_request', message: 'Send users with a platform and an id.' } };
    if (users.length > 100) return { status: 400, body: { error: 'too_many', message: 'Look up at most 100 users at once.' } };
    const seen = new Set();
    const found = users.filter((u) => !seen.has(`${u.platform}/${u.id.trim()}`) && seen.add(`${u.platform}/${u.id.trim()}`))
      .map((u) => userOf(u.platform.toUpperCase(), u.id.trim())).filter(Boolean);
    return { status: 200, body: { users: found } };
  }
  const who = pathname.match(/^\/v1\/users\/(twitch|kick|discord)\/([^/]+)$/);
  if (method === 'GET' && who) {
    const u = userOf(who[1].toUpperCase(), decodeURIComponent(who[2]).trim());
    if (!u) return { status: 404, body: { error: 'not_found', message: 'No cyex.tv account has this connection.' } };
    return { status: 200, body: u };
  }
  return null;
}
