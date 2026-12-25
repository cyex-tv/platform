// Mock API: an account found by a platform user ID (ADR 0084): GET /v1/users/{platform}/{id} and
// POST /v1/users/lookup. Only the mock account has ids: its linked ones, and the chatter ids the mock is linked
// to real chat with (see extension.mjs). Its twitch or kick id shows only when it is the one asked, Discord's
// always; a blocked account is hidden, as on the profile.
import { ME_ID } from './config.mjs';
import { CHANNELS, myIdentities } from './account.mjs';
import { accountCosmetics, accountProfile, connectionOwner } from './people.mjs';
import { activityPageAnswer } from './activity.mjs';
import { subscriptionAge } from './subscription.mjs';
import { statusOf } from './admin.mjs';
import { karmaOf } from './review.mjs';
import { accountSets } from './sets.mjs';
import { ACCOUNT_EDITORS } from './editors.mjs';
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
    roles: profile.roles, badgeId: picked.badgeId, paintId: picked.paintId, fontId: picked.fontId,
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

// The user graph (ADR 0087): `user(id)`, `userByConnection(platform, id)` and `me { user }` answer one
// `User` with every field the mock can fill, built from the same answers as the old per-account
// queries; the answer is pruned to the selection. Fields kept to the account itself (`cosmetics`,
// `editorGrants`, `allRoles`, …) are filled for the mock account signed in, null for anyone else.
export function userGraph(id, { asked = null, session = false, admin = false } = {}) {
  const profile = accountProfile(id);
  if (!profile) return null;
  const own = session && id === ME_ID;
  const shownNow = accountCosmetics([id], true)[0] ?? { badge: null, paint: null, nameColor: null };
  const channel = (p) => CHANNELS.find((c) => c.platform === p && c.account.id === id)?.activeSetId ?? null;
  const connections = (id === ME_ID ? myIdentities() : profile.identities).map((i) => ({
    platform: i.platform, login: i.login, displayName: i.displayName,
    platformUserId: i.platform === 'DISCORD' || (asked && i.platform === asked.platform && i.platformUserId === asked.id) ? i.platformUserId ?? null : null,
  })).sort((a, b) => (asked ? (b.platform === asked.platform) - (a.platform === asked.platform) : 0));
  const personal = [...SETS, ...SHARED_SETS].find((s) => s.kind === 'PERSONAL' && s.owner?.id === id)?.id ?? null;
  const activity = activityPageAnswer({ accountId: id, limit: 30 }, session, admin).data?.accountActivityPage ?? { entries: [], next: null };
  return {
    id, createdAt: profile.createdAt, displayName: profile.account.displayName, avatar: profile.account.avatar ?? null,
    avatarCustom: profile.account.avatarCustom ?? null, avatarPlatform: profile.account.avatar ?? null, account: profile.account,
    connections, roles: profile.roles, roleColor: profile.roleColor, activeSets: profile.activeSets,
    sets: { twitchSetId: channel('TWITCH'), kickSetId: channel('KICK'), personalSetId: personal },
    editors: profile.editors, collectionPublic: profile.collectionPublic,
    badge: shownNow.badge, paint: shownNow.paint, badgeId: shownNow.badge?.id ?? null, paintId: shownNow.paint?.id ?? null, fontId: shownNow.fontId ?? null, nameColor: shownNow.nameColor,
    subscription: statusOf(id).blocked ? null : subscriptionAge(id), activity, listedSets: accountSets(id, 12), eventSets: [],
    channels: [], karma: karmaOf(id),
    cosmetics: null, editorGrants: own ? ACCOUNT_EDITORS : null, allRoles: null,
  };
}
// The `id` asked by `user(id: …)` or `userByConnection(…, id: …)`: the variable, or the literal.
export function graphArg(q, v, field, name) {
  const literal = q.match(new RegExp(`\\b${field}\\s*\\([^)]*\\b${name}\\s*:\\s*(?:"([^"]*)"|([A-Z_]+)|\\$(\\w+))`));
  if (!literal) return undefined;
  return literal[1] ?? literal[2] ?? v[literal[3]];
}
