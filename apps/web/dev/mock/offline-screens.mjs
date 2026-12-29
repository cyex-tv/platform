// Mock API: offline screens (ADR 0093). See ../mock-api.mjs.
//
// Every account's screens, the staff queue and the direct upload. Where the mock account starts:
// MOCK_OFFLINE=<name>, or while it runs GET /mock/offline-screens?s=<name>:
//   ready (default: three, the newest in use) | none | one | flashing | still | off (kept, none shown) |
//   uploading (one waiting for its bytes) | checking | converting (both stay a minute) |
//   failed (convert_failed, with one in use) | failed-<error code> (the same, nothing in use) |
//   spent (no uploads left) | blocked (until 2027/01/15) | banned (for good) | unsubscribed | disabled (feature off) |
//   quiet (as ready, and the staff lists are empty)
// &upload= says how the next uploads go: ok (default) | slow (bytes trickle in, to see the percent) | drop
// (storage refuses them) | <error code> (fails while checking or converting, e.g. blocked, convert_failed).
// The clip is media/offline.mp4, the stills and the frame sheets are drawn here: nothing from outside.
import { createHash } from 'node:crypto';
import { readFileSync } from 'node:fs';
import { BASE, ME_ID, ME_SUMMARY, OTHERS } from './config.mjs';
import { NOTES } from './account.mjs';
import { err } from './sets.mjs';
import { subscribedNow } from './subscription.mjs';

const DAY = 86_400_000;
const HOUR = 3_600_000;
export const LIMITS = {
  maxBytes: 104_857_600, minDurationMs: 1000, maxDurationMs: 15_000, minWidth: 1280, minHeight: 720, maxWidth: 3840, maxHeight: 2160, maxFps: 30, history: 3, uploadsPerDay: 5,
  formats: ['video/mp4', 'video/quicktime', 'video/webm', 'image/gif', 'image/png', 'image/webp', 'image/jpeg'],
};
const ERRORS = {
  unsupported_format: "That kind of file isn't supported.", too_large: 'The file is over 100 MB.', too_short: 'The clip is shorter than 1 second.', too_long: 'The clip is longer than 15 seconds.',
  too_small: 'The picture is smaller than 1280x720.', too_big: 'The picture is larger than 3840x2160.', blocked: "That file was removed by staff and can't be uploaded again.",
  unreadable: "The file can't be read.", convert_failed: "The file couldn't be converted.", restricted: "You can't upload offline screens.",
};
const CLIP = readFileSync(new URL('./media/offline.mp4', import.meta.url));
const sha = (text) => createHash('sha256').update(text).digest('hex');

let seq = 0;
const nextId = () => `01JD8XFFSC${String((seq += 1)).padStart(16, '0')}`;
function screen(n, { state = 'READY', animated = true, flashing = false, at = Date.now() - n * 2 * DAY, w = 1920, h = 1080, ms = 8000, code = null } = {}) {
  const id = nextId();
  return { id, sha: sha(`mock-screen-${id}`), hue: (seq * 67 + 200) % 360, state, animated, flashing, at, w, h, ms: animated ? ms : null, code, from: 0, checkMs: 0, convertMs: 0, fate: 'ok', use: false };
}

/** Each account's screens: { list (newest first), currentId, twitch, kick, stop, left }. */
const ACCOUNTS = new Map();
const blank = () => ({ list: [], currentId: null, twitch: true, kick: true, stop: null, left: LIMITS.uploadsPerDay });
/** The files staff removed, newest first: { sha256, createdAt, by }. */
const BLOCKED = [];
/** What staff removed, for the Removed tab: { id, at, account, by, reason, sha256 }. */
const REMOVED = [];
const UPLOADS = new Map();
let enabled = true;
let subbed = true;
let fate = 'ok';
let quiet = false;

function scenario(name, upload = 'ok') {
  seq = 0;
  enabled = name !== 'disabled';
  subbed = name !== 'unsubscribed';
  quiet = name === 'quiet';
  fate = upload;
  UPLOADS.clear();
  const me = blank();
  const three = () => [screen(1), screen(2, { w: 2560, h: 1440, ms: 12_500 }), screen(4, { animated: false, w: 3840, h: 2160 })];
  const now = Date.now();
  if (name === 'none') me.list = [];
  else if (name === 'one') me.list = [screen(1)];
  else if (name === 'flashing') me.list = [screen(1, { flashing: true }), screen(2)];
  else if (name === 'still') me.list = [screen(1, { animated: false }), screen(2)];
  else if (name === 'uploading') me.list = [screen(0, { state: 'UPLOADING', at: now }), ...three()];
  else if (name === 'checking') me.list = [Object.assign(screen(0, { state: 'CHECKING', at: now }), { from: now, checkMs: 60_000, convertMs: 6000, use: true }), ...three()];
  else if (name === 'converting') me.list = [Object.assign(screen(0, { state: 'CONVERTING', at: now }), { from: now - 20_000, checkMs: 1, convertMs: 60_000, use: true }), ...three()];
  else if (name === 'failed') me.list = [screen(0, { state: 'FAILED', at: now, code: 'convert_failed' }), ...three()];
  else if (name.startsWith('failed-')) me.list = [screen(0, { state: 'FAILED', at: now, code: name.slice(7) })];
  else me.list = three();
  me.currentId = name === 'off' ? null : (me.list.find((s) => s.state === 'READY')?.id ?? null);
  if (name === 'spent') me.left = 0;
  if (name === 'blocked') me.stop = stopOf('2027-01-15T18:00:00.000Z', 'Offline screen with a gambling advert.', OTHERS[1].id);
  if (name === 'banned') me.stop = stopOf(null, 'Repeated rule-breaking offline screens.', OTHERS[1].id);
  ACCOUNTS.clear();
  ACCOUNTS.set(ME_ID, me);
  // Staff: enough uploads for a second page. quietoak's is reported, nora_byte's flashes and is stopped.
  OTHERS.forEach((o, i) => {
    const a = blank();
    a.list = [0, 1, 2].map((k) => screen(1 + i / 6 + k * 3, { animated: (i + k) % 5 !== 2, flashing: i === 1 && k === 0, w: i % 3 ? 1920 : 3840, h: i % 3 ? 1080 : 2160, ms: 2000 + ((i * 1700 + k * 900) % 13_000) }));
    a.currentId = i === 4 ? null : a.list[0].id;
    ACCOUNTS.set(o.id, a);
  });
  ACCOUNTS.get(OTHERS[1].id).stop = stopOf('2027-01-15T18:00:00.000Z', 'Showed another streamer’s clip twice.', ME_ID);
  BLOCKED.length = 0;
  REMOVED.length = 0;
  for (const [n, who, by, reason, days, held] of [[1, OTHERS[3], OTHERS[1], 'Shows a clip that belongs to someone else.', 2, true], [2, OTHERS[5], ME_SUMMARY, 'Flashing advert.', 9, true], [3, OTHERS[6], OTHERS[1], 'Not safe for work.', 30, false]]) {
    const at = new Date(now - days * DAY).toISOString();
    const sha256 = sha(`mock-removed-screen-${n}`);
    REMOVED.push({ id: `01JD8XFFRM${String(n).padStart(16, '0')}`, at, account: who, by: by.id, reason, sha256 });
    if (held) BLOCKED.push({ sha256, createdAt: at, by: by.id });
  }
}
const stopOf = (until, reason, by) => ({ id: `01JD8XFFRS${String(Date.now()).padStart(16, '0')}`, until, reason, by, at: new Date(Date.now() - DAY).toISOString() });

function stateOf(id) {
  if (!ACCOUNTS.has(id)) ACCOUNTS.set(id, blank());
  const a = ACCOUNTS.get(id);
  if (a.stop?.until && Date.parse(a.stop.until) <= Date.now()) a.stop = null;
  for (const s of a.list) {
    if (s.state !== 'CHECKING' && s.state !== 'CONVERTING') continue;
    const past = Date.now() - s.from;
    const fail = (code) => Object.assign(s, { state: 'FAILED', code });
    if (past < s.checkMs) continue;
    if (s.fate !== 'ok' && s.fate !== 'convert_failed') fail(s.fate);
    else if (past < s.checkMs + s.convertMs / 2 || (s.fate === 'ok' && past < s.checkMs + s.convertMs)) s.state = 'CONVERTING';
    else if (s.fate === 'convert_failed') fail('convert_failed');
    else {
      s.state = 'READY';
      if (s.use) a.currentId = s.id;
      // The oldest finished ones over the limit go, never the one in use.
      const done = a.list.filter((x) => x.state === 'READY');
      for (const old of done.slice(LIMITS.history)) if (old.id !== a.currentId) a.list = a.list.filter((x) => x !== old);
    }
  }
  return a;
}

const progress = (s) => (s.state === 'READY' ? 100 : s.state === 'CONVERTING' ? Math.min(99, Math.floor(((Date.now() - s.from - s.checkMs) / s.convertMs) * 100)) : 0);
function out(s) {
  const ready = s.state === 'READY';
  const heights = [2160, 1080, 720].filter((h) => h === 720 || h <= s.h);
  return {
    id: s.id, state: s.state, progress: progress(s), errorCode: s.code, error: s.code ? (ERRORS[s.code] ?? null) : null, animated: s.animated, width: s.w, height: s.h, durationMs: s.ms, flashing: s.flashing,
    createdAt: new Date(s.at).toISOString(), posterUrl: ready ? `${BASE}/offline-screens/${s.id}/poster.webp` : null,
    files: ready && s.animated ? heights.map((h) => ({ height: h, url: `${BASE}/offline-screens/${s.id}/${h}.mp4`, bytes: Math.round((h * h * s.ms) / 2600) })) : [],
  };
}
const subscriber = (id) => (id === ME_ID ? subbed && subscribedNow() : true);
const person = (id) => {
  const o = [ME_SUMMARY, ...OTHERS].find((x) => x.id === id);
  return o ? { id: o.id, displayName: o.displayName, avatar: o.avatar ?? null } : null;
};

export function myOfflineScreens() {
  const a = stateOf(ME_ID);
  const cur = a.list.find((s) => s.id === a.currentId);
  return {
    enabled, subscribed: subscriber(ME_ID), current: cur ? out(cur) : null, history: a.list.map(out), twitch: a.twitch, kick: a.kick,
    blocked: a.stop ? { until: a.stop.until } : null, uploadsLeft: a.left, limits: LIMITS,
  };
}
const shownOf = (id, a) => enabled && subscriber(id) && !!a.currentId && (a.twitch || a.kick);
function adminOut(id) {
  const a = stateOf(id);
  const cur = a.list.find((s) => s.id === a.currentId);
  return {
    current: cur ? out(cur) : null, shown: shownOf(id, a), screens: a.list.filter((s) => s.state === 'READY').length,
    restriction: a.stop ? { id: a.stop.id, until: a.stop.until, reason: a.stop.reason, createdAt: a.stop.at, createdBy: person(a.stop.by) } : null,
  };
}

/** The screen an account has set, as a report names it, or null. */
export function reportedScreen(id) {
  const a = stateOf(id);
  const cur = a.list.find((s) => s.id === a.currentId);
  return cur ? out(cur) : null;
}
/** Staff remove one of an account's screens (null: the one set) with its bytes everywhere, and block the file. */
export function removeScreenOf(id, screenId, reason, by = ME_ID) {
  const a = stateOf(id);
  const s = a.list.find((x) => x.id === (screenId ?? a.currentId));
  if (!s) return false;
  const at = new Date().toISOString();
  if (!BLOCKED.some((b) => b.sha256 === s.sha)) BLOCKED.unshift({ sha256: s.sha, createdAt: at, by });
  REMOVED.unshift({ id: nextId(), at, account: person(id), by, reason, sha256: s.sha });
  for (const [owner, b] of ACCOUNTS) {
    const had = b.list.length;
    b.list = b.list.filter((x) => x.sha !== s.sha);
    if (b.list.length === had) continue;
    if (!b.list.some((x) => x.id === b.currentId)) b.currentId = null;
    if (owner === ME_ID) NOTES.unshift({ id: `01JD8XFFNO${String(Date.now()).padStart(16, '0')}`, kind: 'account.offline_screen_removed', payload: JSON.stringify({ reason }), createdAt: at, read: false });
  }
  return true;
}

/** Screens shown now with open reports, for the admin rail (AdminCounts). */
export const screensReported = (reports) => (quiet ? 0 : [...ACCOUNTS].filter(([id, a]) => a.currentId && reports.some((r) => r.screenOf === id)).length);

function queue(v, reports) {
  const on = (id) => reports.filter((r) => r.screenOf === id);
  let rows = [];
  if (quiet) rows = [];
  else if (v.tab === 'REMOVED')
    rows = REMOVED.map((r) => ({ id: r.id, at: r.at, account: r.account ? { id: r.account.id, displayName: r.account.displayName, avatar: r.account.avatar ?? null } : null, screen: null, framesUrl: null, shown: false, openReports: 0,
      reasons: [r.reason], removedBy: person(r.by), sha256: r.sha256, blocked: BLOCKED.some((b) => b.sha256 === r.sha256) }));
  else {
    for (const [id, a] of ACCOUNTS) {
      stateOf(id);
      for (const s of a.list) {
        if (s.state !== 'READY') continue;
        const about = s.id === a.currentId ? on(id) : [];
        if (v.tab === 'REPORTED' && !about.length) continue;
        rows.push({ id: s.id, at: new Date(s.at).toISOString(), account: person(id), screen: out(s), framesUrl: s.animated ? `${BASE}/offline-screens/${s.id}/frames.webp` : null, shown: s.id === a.currentId && shownOf(id, a),
          openReports: about.length, reasons: about.map((r) => r.reason), removedBy: null, sha256: s.sha, blocked: BLOCKED.some((b) => b.sha256 === s.sha) });
      }
    }
    rows.sort((x, y) => Date.parse(y.at) - Date.parse(x.at));
  }
  const from = Number(v.after ?? 0) || 0;
  const per = Math.min(50, v.perPage ?? 24);
  return { items: rows.slice(from, from + per), next: rows.length > from + per ? String(from + per) : null };
}

const SUB_ERR = 'Offline screens are for subscribers.';
const stopText = (s) => (s.until ? `You can't upload offline screens until ${s.until.slice(0, 10).replaceAll('-', '/')}.` : "You can't upload offline screens anymore.");

/** The signed-in GraphQL operations; null when the operation is none of these. `reports` are the open reports. */
export function signedInOfflineScreens(op, body, v, ADMIN, reports) {
  const me = stateOf(ME_ID);
  const staff = (fn) => {
    if (!ADMIN) return err('Requires offline_screens.remove or offline_screens.restrict.', 'forbidden');
    if (v.accountId === ME_ID) return err("You can't moderate your own account.", 'own_account');
    if ('reason' in v && !String(v.reason ?? '').trim()) return err('Give a reason.', 'bad_reason');
    return fn();
  };
  switch (op) {
    case 'MyOfflineScreens':
      return { data: { myOfflineScreens: myOfflineScreens() } };
    case 'SetOfflineScreen':
      if (v.id != null && !subscriber(ME_ID)) return err(SUB_ERR, 'subscription_required');
      if (v.id != null && !me.list.some((s) => s.id === v.id && s.state === 'READY')) return err('Not found.', 'not_found');
      me.currentId = v.id ?? null;
      for (const s of me.list) s.use = false;
      return { data: { setOfflineScreen: myOfflineScreens() } };
    case 'SetOfflineScreenPlatforms':
      if (typeof v.twitch === 'boolean') me.twitch = v.twitch;
      if (typeof v.kick === 'boolean') me.kick = v.kick;
      return { data: { setOfflineScreenPlatforms: myOfflineScreens() } };
    case 'DeleteOfflineScreen':
      if (!me.list.some((s) => s.id === v.id)) return err('Not found.', 'not_found');
      me.list = me.list.filter((s) => s.id !== v.id);
      if (me.currentId === v.id) me.currentId = null;
      UPLOADS.delete(v.id);
      return { data: { deleteOfflineScreen: myOfflineScreens() } };
    case 'AccountOfflineScreen':
      if (!ADMIN) return err('Requires users.view, offline_screens.remove or offline_screens.restrict.', 'forbidden');
      return { data: { accountOfflineScreen: adminOut(v.accountId) } };
    case 'OfflineScreenQueue':
      if (!ADMIN) return err('Requires offline_screens.remove or offline_screens.restrict.', 'forbidden');
      return { data: { offlineScreenQueue: queue(v, reports) } };
    case 'RemoveAccountOfflineScreen':
      return staff(() => {
        const a = stateOf(v.accountId);
        const was = v.id == null || v.id === a.currentId;
        if (!removeScreenOf(v.accountId, v.id ?? null, v.reason.trim())) return err('Not found.', 'not_found');
        if (was) for (let k = reports.length - 1; k >= 0; k--) if (reports[k].screenOf === v.accountId) reports.splice(k, 1);
        return { data: { removeAccountOfflineScreen: true } };
      });
    case 'RestrictOfflineScreenUploads':
      return staff(() => {
        if (v.until && Date.parse(v.until) <= Date.now()) return err('The end must be in the future.', 'bad_time');
        const a = stateOf(v.accountId);
        a.stop = { ...stopOf(v.until ?? null, v.reason.trim(), ME_ID), at: new Date().toISOString() };
        a.list = a.list.filter((s) => !['UPLOADING', 'CHECKING', 'CONVERTING'].includes(s.state));
        if (v.removeCurrent) removeScreenOf(v.accountId, null, v.reason.trim());
        return { data: { restrictOfflineScreenUploads: adminOut(v.accountId) } };
      });
    case 'LiftOfflineScreenRestriction':
      return staff(() => {
        stateOf(v.accountId).stop = null;
        return { data: { liftOfflineScreenRestriction: adminOut(v.accountId) } };
      });
    case 'BlockedOfflineScreens':
      if (!ADMIN) return err('Requires offline_screens.remove.', 'forbidden');
      return { data: { blockedOfflineScreens: { total: BLOCKED.length, items: BLOCKED.map((b) => ({ sha256: b.sha256, createdAt: b.createdAt, createdBy: person(b.by) })) } } };
    case 'LiftOfflineScreenBlock': {
      if (!ADMIN) return err('Requires offline_screens.remove.', 'forbidden');
      const at = BLOCKED.findIndex((b) => b.sha256 === String(v.sha256 ?? '').trim());
      if (at >= 0) BLOCKED.splice(at, 1);
      return { data: { liftOfflineScreenBlock: at >= 0 } };
    }
    default:
      return null;
  }
}

const no = (status, error, message, details) => ({ status, body: { error, message, ...(details ? { details } : {}) } });

/** POST /v1/me/offline-screen/uploads: { size, content_type }. */
export function startScreenUpload(input) {
  const a = stateOf(ME_ID);
  if (!enabled) return no(501, 'offline_screens_off', 'Offline screens aren’t available here.');
  if (!subscriber(ME_ID)) return no(403, 'subscription_required', SUB_ERR);
  if (a.stop) return no(403, 'offline_screen_restricted', stopText(a.stop));
  if (!LIMITS.formats.includes(input?.content_type)) return no(415, 'unsupported_media_type', 'Upload MP4, MOV, WebM, GIF, PNG, WebP or JPEG.');
  if (!Number.isInteger(input.size) || input.size < 1) return no(400, 'bad_form', 'size is the file’s length in bytes, at least 1.');
  if (input.size > LIMITS.maxBytes) return no(413, 'too_large', 'The file is over 100 MB, the most an offline screen can be.', { limit: LIMITS.maxBytes, current: input.size });
  if (a.list.some((s) => ['UPLOADING', 'CHECKING', 'CONVERTING'].includes(s.state))) return no(409, 'upload_in_progress', 'Another upload is in progress.');
  if (a.left < 1) return no(429, 'rate_limited', 'You can upload 5 offline screens in 24 hours.');
  a.left -= 1;
  a.list = a.list.filter((s) => s.state !== 'FAILED');
  const s = screen(0, { state: 'UPLOADING', at: Date.now(), animated: !/png|jpeg|webp/.test(input.content_type) });
  s.hue = Math.floor(Math.random() * 360);
  a.list.unshift(s);
  UPLOADS.set(s.id, { size: input.size, type: input.content_type, bytes: 0, done: false });
  return { status: 201, body: { id: s.id, method: 'PUT', url: `${BASE}/mock-storage/offline/${s.id}`, headers: { 'content-length': String(input.size), 'content-type': input.content_type }, expires_at: new Date(Date.now() + HOUR).toISOString() } };
}

/** PUT to the mock's storage, as R2 answers a presigned URL: only the signed length and type. Returns the status. */
export async function storeScreen(req, id) {
  const up = UPLOADS.get(id);
  let got = 0;
  try {
    for await (const chunk of req) {
      got += chunk.length;
      if (fate === 'slow') await new Promise((r) => setTimeout(r, 40));
    }
  } catch {
    return 0; // the page let go of it
  }
  if (!up || fate === 'drop' || got !== up.size || req.headers['content-type'] !== up.type) return 403;
  up.bytes = got;
  return 200;
}

/** POST /v1/me/offline-screen/uploads/{id}/finalize. */
export function finishScreenUpload(id) {
  const s = stateOf(ME_ID).list.find((x) => x.id === id);
  const up = UPLOADS.get(id);
  if (!s || !up) return no(404, 'not_found', 'Not found.');
  if (up.done) return no(409, 'already_finalized', 'This upload was already finalized.');
  if (!up.bytes) return no(409, 'upload_missing', 'Nothing has been uploaded yet.');
  up.done = true;
  const quick = process.env.MOCK_RUN_MS === '1';
  Object.assign(s, { state: 'CHECKING', from: Date.now(), checkMs: quick ? 1 : 2500, convertMs: quick ? 1 : 9000, use: true, fate: fate in ERRORS ? fate : 'ok' });
  return { status: 202, body: myOfflineScreens() };
}

/** GET /v1/offline-screens/{platform}/{channel_id}: what a viewer gets; the mock account's Twitch channel has one. */
export function channelScreen(platform, channelId) {
  const a = stateOf(ME_ID);
  const cur = a.list.find((s) => s.id === a.currentId);
  if (!cur || channelId !== '141981764' || platform !== 'twitch' || !a.twitch || !shownOf(ME_ID, a)) return { screen: null };
  const { id, animated, width, height, durationMs, flashing, posterUrl, files } = out(cur);
  return { screen: { id, animated, width, height, durationMs, flashing, posterUrl, files } };
}

const find = (id) => [...ACCOUNTS.values()].flatMap((a) => a.list).find((s) => s.id === id);
const scene = (s, x, y, w, h, t) => {
  const c = `hsl(${s.hue} 30% 22%)`;
  return `<g transform="translate(${x} ${y}) scale(${w / 1280} ${h / 720})"><rect width="1280" height="720" fill="${c}"/><circle cx="${240 + t * 800}" cy="400" r="150" fill="hsl(${(s.hue + 40) % 360} 45% 50%)"/>
<rect y="560" width="1280" height="160" fill="hsl(${s.hue} 30% 14%)"/><text x="640" y="200" font-family="sans-serif" font-size="84" font-weight="700" text-anchor="middle" fill="#fff">Back soon</text></g>`;
};
/** The still or the sheet of six frames of a screen, as an SVG; null when there is none. */
export function screenArt(id, which) {
  const s = find(id);
  if (!s) return null;
  if (which === 'poster') return `<svg xmlns="http://www.w3.org/2000/svg" width="1280" height="720" viewBox="0 0 1280 720">${scene(s, 0, 0, 1280, 720, 0.4)}</svg>`;
  return `<svg xmlns="http://www.w3.org/2000/svg" width="960" height="360" viewBox="0 0 960 360">${[0, 1, 2, 3, 4, 5].map((i) => scene(s, (i % 3) * 320, Math.floor(i / 3) * 180, 320, 180, i / 5)).join('')}</svg>`;
}
/** The clip, with byte ranges as a media host answers them (a browser needs those to loop). */
export function sendClip(req, res) {
  const m = /^bytes=(\d+)-(\d*)$/.exec(req.headers.range ?? '');
  const head = { 'content-type': 'video/mp4', 'accept-ranges': 'bytes', 'cache-control': 'public, max-age=31536000, immutable' };
  if (!m) return void res.writeHead(200, { ...head, 'content-length': CLIP.length }).end(CLIP);
  const from = Number(m[1]);
  const to = m[2] ? Math.min(Number(m[2]), CLIP.length - 1) : CLIP.length - 1;
  if (from > to) return void res.writeHead(416, { 'content-range': `bytes */${CLIP.length}` }).end();
  res.writeHead(206, { ...head, 'content-range': `bytes ${from}-${to}/${CLIP.length}`, 'content-length': to - from + 1 }).end(CLIP.subarray(from, to + 1));
}

export const setOfflineScenario = scenario;
scenario(process.env.MOCK_OFFLINE ?? 'ready');
