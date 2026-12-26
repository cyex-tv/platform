// Mock API: custom profile pictures (ADR 0051). See ../mock-api.mjs.
//
// The mock account's pictures, and one other account's for the staff controls. Where it starts:
// MOCK_AVATARS=five (default: five pictures, the newest animated and in use) | none | one |
// processing | failed | blocked (until 2026/12/24) | banned (for good). Switch while it runs with
// GET /mock/avatars?s=<name>. Custom pictures show only with a subscription: MOCK_SUBSCRIPTION=active.
// Upload file names stand in for the API's refusals: broken.*, toobig.*, ratelimited.*, slow.*
// (stays processing for 8 s), fail.* (fails while processing), blocked.* (a file staff removed, ADR
// 0054: avatar_blocked). A picture staff remove in the mock blocks its bytes the same way. A GIF, APNG or a name with "anim"
// is animated.
import { createHash } from 'node:crypto';
import { BASE, HELP, ME_ID, ME_SUMMARY, OTHERS } from './config.mjs';
import { NOTES, myIdentities } from './account.mjs';
import { err } from './sets.mjs';
import { subscribedNow as subscribed } from './subscription.mjs';

const SIZES = [[32, '1x'], [64, '2x'], [128, '4x'], [256, '8x']];
const DAY = 86_400_000;
export const LIMITS = {
  maxBytes: 8 * 1024 * 1024, maxSide: 2048, maxFrames: 250, maxDurationMs: 15_000, history: 5, uploadsPerHour: 10,
  formats: ['image/png', 'image/gif', 'image/webp', 'image/avif', 'image/jpeg'],
};

const sha = (text) => createHash('sha256').update(text).digest('hex');
/** The picture art each hash draws (the mock's own SVG, served at the API's file names). */
const ART = new Map();

function files(hex, animated, preferred) {
  const url = (stem, still) => `${BASE}/avatars/${hex}/${stem}${still && animated ? '_static' : ''}.webp`;
  const sizes = SIZES.map(([size, stem]) => ({ size, staticUrl: url(stem, true), animatedUrl: animated ? url(stem, false) : null }));
  const d = sizes[2];
  return { animated, animatedPreferred: preferred, staticUrl: d.staticUrl, animatedUrl: d.animatedUrl, sizes };
}

let seq = 0;
function pic(n, { animated = false, state = 'READY', at = Date.now() - n * 3 * DAY, w = 512, h = 512, error = null } = {}) {
  seq += 1;
  const hex = sha(`mock-avatar-${n}-${seq}`);
  ART.set(hex, { hue: (n * 83 + 15) % 360, animated, shape: n % 3 });
  return { id: `01JD8XAVTR${String(seq).padStart(16, '0')}`, sha: hex, state, error, animated, width: w, height: h, createdAt: new Date(at).toISOString(), readyAt: 0 };
}

/** Each account's pictures: { pictures (newest first), currentId, animated, blocked }. */
const ACCOUNTS = new Map();
/** The files staff removed, newest first (ADR 0054): { sha256, createdAt, by }. Only the hash is kept. */
export const BLOCKED_HASHES = [];

function scenario(name) {
  seq = 0;
  ART.clear();
  const five = () => [pic(1, { animated: true, at: Date.now() - 2 * DAY }), pic(2, { w: 640, h: 400 }), pic(3), pic(4, { animated: true }), pic(5)];
  const me = { pictures: [], currentId: null, animated: true, blocked: null };
  if (name === 'none') {
    // nothing yet
  } else if (name === 'one') {
    me.pictures = [pic(1)];
  } else if (name === 'processing') {
    me.pictures = [pic(1, { state: 'PROCESSING', at: Date.now() }), ...five().slice(0, 4)];
    Object.assign(me.pictures[0], { readyAt: Date.now() + 6000, useWhenReady: true });
  } else if (name === 'failed') {
    me.pictures = [pic(1, { state: 'FAILED', at: Date.now(), error: "That picture couldn't be processed. Try another file." }), ...five().slice(0, 4)];
  } else {
    me.pictures = five();
  }
  me.currentId = me.pictures.find((p) => p.state === 'READY')?.id ?? null;
  if (name === 'blocked') me.blocked = { until: '2026-12-24T12:00:00.000Z', reason: 'Picture broke the rules on impersonation.', by: OTHERS[1].id, at: new Date(Date.now() - DAY).toISOString(), id: '01JD8XAVRS0000000000000001' };
  if (name === 'banned') me.blocked = { until: null, reason: 'Repeated rule-breaking pictures.', by: OTHERS[1].id, at: new Date(Date.now() - DAY).toISOString(), id: '01JD8XAVRS0000000000000002' };
  ACCOUNTS.clear();
  ACCOUNTS.set(ME_ID, me);
  BLOCKED_HASHES.length = 0;
  BLOCKED_HASHES.push(
    { sha256: sha('mock-removed-picture-1'), createdAt: new Date(Date.now() - 2 * DAY).toISOString(), by: OTHERS[1].id },
    { sha256: sha('mock-removed-picture-2'), createdAt: new Date(Date.now() - 9 * DAY).toISOString(), by: ME_ID },
  );
  // Staff: quietoak shows an animated picture; nora_byte is stopped until a date.
  const oak = { pictures: [pic(7, { animated: true }), pic(8)], currentId: null, animated: true, blocked: null };
  oak.currentId = oak.pictures[0].id;
  ACCOUNTS.set(OTHERS[0].id, oak);
  const nora = { pictures: [pic(9)], currentId: null, animated: true, blocked: { until: '2027-01-15T18:00:00.000Z', reason: 'Uploaded a picture of another streamer.', by: ME_ID, at: new Date(Date.now() - 2 * DAY).toISOString(), id: '01JD8XAVRS0000000000000003' } };
  nora.currentId = nora.pictures[0].id;
  ACCOUNTS.set(OTHERS[1].id, nora);
  if (HELP) for (const a of ACCOUNTS.values()) Object.assign(a, { pictures: [], currentId: null, blocked: null });
  showMine();
}

function stateOf(id) {
  if (!ACCOUNTS.has(id)) ACCOUNTS.set(id, { pictures: [], currentId: null, animated: true, blocked: null });
  const a = ACCOUNTS.get(id);
  // A timed stop ends on its own; a picture's files are made a moment after the upload.
  if (a.blocked?.until && Date.parse(a.blocked.until) <= Date.now()) a.blocked = null;
  for (const p of a.pictures) {
    if (p.state === 'PROCESSING' && p.readyAt && Date.now() >= p.readyAt) {
      if (p.fails) Object.assign(p, { state: 'FAILED', error: "That picture couldn't be processed. Try another file." });
      else {
        p.state = 'READY';
        // An upload becomes the picture once its files are made (the old one shows meanwhile).
        if (p.useWhenReady) a.currentId = p.id;
      }
      p.useWhenReady = false;
    }
  }
  return a;
}
const subscriber = (id) => (id === ME_ID ? subscribed() : true);
const picOut = (p, a) => ({ id: p.id, state: p.state, error: p.error, animated: p.animated, width: p.width, height: p.height, createdAt: p.createdAt, files: files(p.sha, p.animated, a.animated) });

/** The picture an account shows: its custom one while it subscribes and it is ready, else null. */
export function effectiveAvatar(id) {
  const a = stateOf(id);
  const cur = a.pictures.find((p) => p.id === a.currentId);
  if (!cur || cur.state !== 'READY' || !subscriber(id)) return null;
  const f = files(cur.sha, cur.animated, a.animated);
  return a.animated && f.animatedUrl ? `${f.animatedUrl}#animated` : f.staticUrl;
}

/** The picture an account shows now as a report names it (ReportedPicture), or null: none, not ready or not subscribed. */
export function reportedPicture(id) {
  const a = stateOf(id);
  const cur = a.pictures.find((p) => p.id === a.currentId);
  if (!cur || cur.state !== 'READY' || !subscriber(id)) return null;
  const who = [ME_SUMMARY, ...OTHERS].find((o) => o.id === id);
  return {
    sha256: cur.sha,
    current: true,
    blocked: BLOCKED_HASHES.some((b) => b.sha256 === cur.sha),
    account: who ? { id: who.id, displayName: who.displayName, avatar: who.avatar ?? null } : null,
    picture: { id: cur.id, state: cur.state, animated: cur.animated, width: cur.width, height: cur.height, createdAt: cur.createdAt, files: files(cur.sha, cur.animated, a.animated) },
  };
}

/** `account.avatarCustom` on a profile: the account's custom picture while it shows, else null. */
export function avatarCustomOf(id) {
  const shown = reportedPicture(id);
  return shown ? { animated: shown.picture.animated } : null;
}

/** Staff remove the picture an account shows (as content), and block its file. True when there was one. */
export function removePictureOf(id, reason, by = ME_ID) {
  const cur = stateOf(id).pictures.find((p) => p.id === stateOf(id).currentId);
  if (!cur) return false;
  removeCurrent(id, reason, by);
  return true;
}

/** The mock account's summary follows its picture, so every page shows the new one. */
export function showMine() {
  ME_SUMMARY.avatar = effectiveAvatar(ME_ID) ?? myIdentities()[0]?.avatar ?? null;
}

export function myAvatars() {
  const a = stateOf(ME_ID);
  showMine();
  const fb = myIdentities()[0];
  return {
    subscribed: subscribed(), currentId: a.currentId, animated: a.animated,
    pictures: a.pictures.map((p) => picOut(p, a)),
    fallbackPlatform: fb?.platform ?? null, fallbackAvatar: fb?.avatar ?? null,
    blocked: a.blocked ? { until: a.blocked.until } : null,
    limits: LIMITS,
  };
}

function adminOut(id) {
  const a = stateOf(id);
  const cur = a.pictures.find((p) => p.id === a.currentId) ?? null;
  const by = [ME_SUMMARY, ...OTHERS].find((o) => o.id === a.blocked?.by);
  return {
    current: cur ? picOut(cur, a) : null,
    shown: !!(cur && cur.state === 'READY' && subscriber(id)),
    pictures: a.pictures.length,
    restriction: a.blocked ? { id: a.blocked.id, until: a.blocked.until, reason: a.blocked.reason, createdAt: a.blocked.at, createdBy: by ? { id: by.id, displayName: by.displayName, avatar: by.avatar } : null } : null,
  };
}

const blockedErr = (b) => err(b.until ? `You can't upload profile pictures until ${b.until.slice(0, 10).replaceAll('-', '/')}.` : "You can't upload profile pictures anymore.", 'avatar_restricted');
const SUB_ERR = 'Custom profile pictures are for subscribers. Your pictures are kept and show again once you subscribe.';

/** The signed-in GraphQL operations; null when the operation is none of these. */
export function signedInAvatars(op, body, v, ADMIN) {
  switch (op) {
    case 'MyAvatars':
      return { data: { myAvatars: myAvatars() } };
    case 'SetAvatar': {
      const a = stateOf(ME_ID);
      if (v.id != null && !subscribed()) return err(SUB_ERR, 'subscription_required');
      if (v.id != null && !a.pictures.some((p) => p.id === v.id)) return err('Not found.', 'not_found');
      a.currentId = v.id ?? null;
      for (const p of a.pictures) p.useWhenReady = false;
      return { data: { setAvatar: myAvatars() } };
    }
    case 'SetAvatarAnimated':
      stateOf(ME_ID).animated = !!v.animated;
      return { data: { setAvatarAnimated: myAvatars() } };
    case 'DeleteAvatar': {
      const a = stateOf(ME_ID);
      const at = a.pictures.findIndex((p) => p.id === v.id);
      if (at < 0) return err('Not found.', 'not_found');
      a.pictures.splice(at, 1);
      if (a.currentId === v.id) a.currentId = null;
      return { data: { deleteAvatar: myAvatars() } };
    }
    case 'AccountAvatar':
      if (!ADMIN) return err('Requires users.view, avatars.remove or avatars.restrict.', 'forbidden');
      return { data: { accountAvatar: adminOut(v.accountId) } };
    case 'RemoveAccountAvatar': {
      if (!ADMIN) return err('Requires avatars.remove.', 'forbidden');
      if (v.accountId === ME_ID) return err("You can't moderate your own account.", 'own_account');
      if (!String(v.reason ?? '').trim()) return err('Give a reason.', 'bad_reason');
      removeCurrent(v.accountId, v.reason);
      return { data: { removeAccountAvatar: true } };
    }
    case 'RestrictAvatarUploads': {
      if (!ADMIN) return err('Requires avatars.restrict.', 'forbidden');
      if (v.accountId === ME_ID) return err("You can't moderate your own account.", 'own_account');
      if (!String(v.reason ?? '').trim()) return err('Give a reason.', 'bad_reason');
      if (v.until && Date.parse(v.until) <= Date.now()) return err('The end must be in the future.', 'bad_time');
      const a = stateOf(v.accountId);
      a.blocked = { id: `01JD8XAVRS${String(Date.now()).padStart(16, '0')}`, until: v.until ?? null, reason: v.reason.trim(), by: ME_ID, at: new Date().toISOString() };
      if (v.removeCurrent) removeCurrent(v.accountId, v.reason);
      return { data: { restrictAvatarUploads: adminOut(v.accountId) } };
    }
    case 'BlockedPictures': {
      if (!ADMIN) return err('Requires avatars.remove.', 'forbidden');
      const who = (id) => {
        const o = [ME_SUMMARY, ...OTHERS].find((x) => x.id === id);
        return o ? { id: o.id, displayName: o.displayName } : null;
      };
      return { data: { blockedPictures: { total: BLOCKED_HASHES.length, items: BLOCKED_HASHES.slice(0, 100).map((b) => ({ sha256: b.sha256, createdAt: b.createdAt, createdBy: who(b.by) })) } } };
    }
    case 'LiftPictureBlock': {
      if (!ADMIN) return err('Requires avatars.remove.', 'forbidden');
      const at = BLOCKED_HASHES.findIndex((b) => b.sha256 === String(v.sha256 ?? '').trim());
      if (at >= 0) BLOCKED_HASHES.splice(at, 1);
      return { data: { liftPictureBlock: at >= 0 } };
    }
    case 'LiftAvatarRestriction': {
      if (!ADMIN) return err('Requires avatars.restrict.', 'forbidden');
      if (v.accountId === ME_ID) return err("You can't moderate your own account.", 'own_account');
      stateOf(v.accountId).blocked = null;
      return { data: { liftAvatarRestriction: adminOut(v.accountId) } };
    }
    default:
      return null;
  }
}

function removeCurrent(id, reason, by = ME_ID) {
  const a = stateOf(id);
  const cur = a.pictures.find((p) => p.id === a.currentId);
  if (!cur) return;
  // The file can't be uploaded again until a moderator lifts the block (ADR 0054).
  if (!BLOCKED_HASHES.some((b) => b.sha256 === cur.sha)) BLOCKED_HASHES.unshift({ sha256: cur.sha, createdAt: new Date().toISOString(), by });
  // The content goes for every account holding the same file.
  for (const [owner, b] of ACCOUNTS) {
    const had = b.pictures.some((p) => p.sha === cur.sha);
    b.pictures = b.pictures.filter((p) => p.sha !== cur.sha);
    if (had && !b.pictures.some((p) => p.id === b.currentId)) b.currentId = null;
    if (had && owner === ME_ID)
      NOTES.unshift({ id: `01JD8XAVNO${String(Date.now()).padStart(16, '0')}`, kind: 'account.avatar_removed', payload: JSON.stringify({ reason: reason.trim() }), createdAt: new Date().toISOString(), read: false });
  }
  ART.delete(cur.sha);
}

/** POST /v1/me/avatar. `file` is the multipart part ({ data, filename, type }), or undefined. */
export async function uploadAvatar(file) {
  const a = stateOf(ME_ID);
  if (!subscribed()) return { status: 403, body: { error: 'subscription_required', message: SUB_ERR } };
  if (a.blocked) return { status: 403, body: { error: 'avatar_restricted', message: blockedErr(a.blocked).errors[0].message } };
  if (!file?.data?.length) return { status: 400, body: { error: 'bad_form', message: 'Attach the picture as `file`.' } };
  const name = (file.filename ?? '').toLowerCase();
  if (name.startsWith('broken')) return { status: 422, body: { error: 'invalid_image', message: 'That file isn’t a valid image. Try a GIF, PNG, APNG, JPEG, WebP or AVIF that opens elsewhere.' } };
  if (name.startsWith('toobig') || file.data.length > LIMITS.maxBytes)
    return { status: 413, body: { error: 'too_large', message: 'The file is over 8 MB, the most a picture can be.', details: { limit: LIMITS.maxBytes, current: Math.max(file.data.length, LIMITS.maxBytes + 1) } } };
  const sent = createHash('sha256').update(file.data).digest('hex');
  if (name.startsWith('blocked') || BLOCKED_HASHES.some((b) => b.sha256 === sent))
    return { status: 403, body: { error: 'avatar_blocked', message: "That picture was removed by staff and can't be uploaded again." } };
  if (name.startsWith('ratelimited')) return { status: 429, body: { error: 'rate_limited', message: 'That’s a lot of pictures. Try again in an hour.' } };
  await new Promise((r) => setTimeout(r, 900)); // long enough to see the progress
  const hex = createHash('sha256').update(file.data).digest('hex');
  const animated = /gif|apng/.test(file.type ?? '') || name.endsWith('.gif') || name.includes('anim') || file.data.subarray(0, 32).includes('avis');
  const old = a.pictures.findIndex((p) => p.sha === hex);
  let p;
  if (old >= 0) {
    [p] = a.pictures.splice(old, 1);
  } else {
    seq += 1;
    p = { id: `01JD8XAVTR${String(seq).padStart(16, '0')}`, sha: hex, state: 'PROCESSING', error: null, animated, width: 512, height: 512, createdAt: new Date().toISOString(),
      readyAt: Date.now() + (name.startsWith('slow') ? 8000 : 1800), fails: name.startsWith('fail') };
    ART.set(hex, { hue: parseInt(hex.slice(0, 2), 16) * 1.4, animated, shape: parseInt(hex.slice(2, 3), 16) % 3 });
  }
  a.pictures.unshift(p);
  for (const x of a.pictures) x.useWhenReady = false;
  if (p.state === 'READY') a.currentId = p.id;
  else p.useWhenReady = true;
  if (a.pictures.length > LIMITS.history) {
    // A failed one goes first, else the oldest that isn't the one shown.
    const old = [...a.pictures].reverse().filter((x) => x.id !== a.currentId && x.id !== p.id);
    const drop = old.find((x) => x.state === 'FAILED') ?? old[0];
    a.pictures = a.pictures.filter((x) => x !== drop);
  }
  return { status: 202, body: myAvatars() };
}

/** GET /v1/avatars/users?platform=&ids=: what each chatter shows (REST shape, snake_case). */
export function userAvatars(platform, ids) {
  const me = myIdentities().find((i) => i.platform === platform);
  const users = [];
  for (const id of ids) {
    if (me && id === me.platformUserId) {
      const a = stateOf(ME_ID);
      const cur = a.pictures.find((p) => p.id === a.currentId);
      const custom = cur && cur.state === 'READY' && subscribed() ? files(cur.sha, cur.animated, a.animated) : null;
      users.push({ platformUserId: id, platformUrl: me.avatar ?? null, custom });
    }
  }
  return { users };
}

/** The art at `/avatars/<sha>/<n>x[_static].webp` (an SVG; an animated one moves unless `_static`). */
export function avatarArt(hex, stem, still) {
  const art = ART.get(hex);
  if (!art) return null;
  const { hue, animated, shape } = art;
  const bg = `hsl(${hue} 60% 42%)`;
  const fg = `hsl(${(hue + 160) % 360} 80% 70%)`;
  const move = animated && !still;
  const spin = move ? `<animateTransform attributeName="transform" type="rotate" from="0 32 32" to="360 32 32" dur="3s" repeatCount="indefinite"/>` : '';
  const body =
    shape === 0
      ? `<g><rect x="16" y="16" width="32" height="32" rx="3" fill="${fg}"/>${spin}</g>`
      : shape === 1
        ? `<g><circle cx="32" cy="24" r="10" fill="${fg}"/><circle cx="32" cy="44" r="6" fill="${fg}" opacity=".7"/>${spin}</g>`
        : `<g><path d="M32 12 52 48H12z" fill="${fg}"/>${spin}</g>`;
  const tag = animated ? `<text x="60" y="61" font-size="8" font-family="monospace" text-anchor="end" fill="#fff" opacity=".8">${still ? 'still' : 'anim'}</text>` : '';
  return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64" width="${{ '1x': 32, '2x': 64, '4x': 128, '8x': 256 }[stem] ?? 128}" height="${{ '1x': 32, '2x': 64, '4x': 128, '8x': 256 }[stem] ?? 128}"><rect width="64" height="64" fill="${bg}"/>${body}${tag}</svg>`;
}

export const setAvatarScenario = scenario;
scenario(process.env.MOCK_AVATARS ?? 'five');
