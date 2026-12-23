// Mock API: the emote page's Channels and Activity tabs, and deleted emotes for staff. See
// ../mock-api.mjs.
//
// As the API (apps/api/src/lifecycle.rs, catalog::emote_channel_uses, moderation::deleted_for_staff):
// - emoteChannelUses: emoteChannels with each channel's set, the emote's name there and when it was added;
// - emoteLifecycle: what happened to the emote itself, newest first, never set changes. Staff
//   (`admin`) see who did what; everyone else sees the owner's own lines named, staff unnamed;
// - deleted emotes (DELETED) only for staff with `emotes.view_deleted` (the mock's admin session):
//   their page, and search and the header search with `includeDeleted` (`forbidden` otherwise).
import { OTHERS } from './config.mjs';
import { ALL } from './emotes.mjs';
import { emoteChannels } from './directory.mjs';
import { SETS } from './set-data.mjs';

const at = (base, minutes) => new Date(Date.parse(base) + minutes * 60_000).toISOString();

const DAY = 86_400_000;
/** A deletion `at`, restorable for 7 days (as the API's `restorableUntil`). */
const deletion = (at, by) => ({ at: new Date(at).toISOString(), by, restorableUntil: new Date(at + 7 * DAY).toISOString() });

// Three deleted emotes, made from listed ones (new IDs): one deleted by staff, one by its owner,
// both restorable, and one deleted 9 days ago (too late to restore).
export const DELETED = [0, 1, 2]
  .filter((i) => ALL[i])
  .map((i) => {
    const src = ALL[i];
    const by = i === 0 ? OTHERS[1] ?? null : src.owner;
    return {
      ...structuredClone(src),
      id: `01JDDE7E7ED00000000000000${'ABC'[i]}`,
      name: `${src.name}Old`,
      channelCount: 0,
      deleted: deletion(Date.now() - (i === 2 ? 9 : i + 2) * DAY, by),
    };
  });

/** Marks an emote deleted (the mock's DeleteEmote): staff can still open it. */
export function rememberDeleted(e, by) {
  if (!e || DELETED.some((d) => d.id === e.id)) return;
  DELETED.push({ ...e, channelCount: 0, deleted: deletion(Date.now(), by ?? null) });
}

/** `restoreEmote(id)` as the API: staff only, deleted ones only, within 7 days. `back` puts it back in the live list. */
export function restoreAnswer(v, staff, back) {
  const fail = (message, code) => ({ data: null, errors: [{ message, extensions: { code } }] });
  if (!staff) return fail('Requires emotes.restore.', 'forbidden');
  const i = DELETED.findIndex((d) => d.id === v.id);
  if (i < 0) return fail('This emote isn’t deleted, so there is nothing to restore.', 'not_deleted');
  const e = DELETED[i];
  if (Date.parse(e.deleted.restorableUntil) <= Date.now()) return fail('This emote was deleted more than 7 days ago and can no longer be restored.', 'restore_window_passed');
  DELETED.splice(i, 1);
  const { deleted: _gone, ...live } = e;
  back(live);
  return { data: { restoreEmote: { id: live.id, name: live.name } } };
}

const FORBIDDEN = { data: null, errors: [{ message: 'Requires emotes.view_deleted.', extensions: { code: 'forbidden' } }] };

/** The deleted emote `id` for staff, else null. `by` only for staff (the mock's staff hold audit.view). */
export const deletedEmote = (id, staff) => (staff ? DELETED.find((e) => e.id === id) ?? null : null);

/** What `includeDeleted` adds to a search, or the refusal. `match` keeps the ones the search finds. */
export function deletedHits(v, staff, match) {
  if (!v.includeDeleted) return { hits: [] };
  if (!staff) return { refused: FORBIDDEN };
  return { hits: DELETED.filter(match) };
}

export function emoteChannelUses(e, limit, offset, perAccount = false) {
  if (perAccount) {
    // Every third person has it on their other platform too (the same set, or another one).
    const all = emoteChannelUses(e, e.channelCount, 0);
    return all.slice(offset, offset + limit).map((u, i) => {
      const k = i + offset;
      if (k % 3 !== 1) return u;
      const set = k % 2 ? { id: u.setId, name: u.setName } : (SETS.find((s) => s.id !== u.setId) ?? SETS[0]);
      const channel = { ...u.channel, platform: u.channel.platform === 'KICK' ? 'TWITCH' : 'KICK', login: `${u.channel.login}_2` };
      return { ...u, others: [{ ...u, setId: set.id, setName: set.name, alias: e.name, aliases: [e.name], channel, others: [] }] };
    });
  }
  return emoteChannels(e, limit, offset).map((c, i) => {
    const k = i + offset;
    const set = SETS.find((s) => s.id === c.activeSetId) ?? SETS[0];
    // Every name it has there, oldest first: now and then renamed, and now and then in twice.
    const aliases = k % 5 === 4 ? [`${e.name}2`] : k % 7 === 6 ? [e.name, `${e.name}_alt`] : [e.name];
    return {
      setId: set.id,
      setName: set.name,
      alias: aliases[aliases.length - 1],
      aliases,
      addedAt: new Date(Date.now() - (k + 1) * 97 * 60_000).toISOString(),
      channel: c,
      others: [],
    };
  });
}

/** The lines of a mock emote's history, newest first. */
export function lifecycleOf(e, staff) {
  if (!e) return [];
  const owner = e.owner ?? null;
  const mod = OTHERS[1] ?? null;
  const lines = [];
  const add = (kind, minutes, actor, extra = {}) =>
    lines.push({ id: `${e.id}-${kind}-${lines.length}`, kind, at: at(e.createdAt, minutes), actor, detail: null, previous: null, ...extra });
  add('UPLOADED', 0, owner);
  if (e.state === 'APPROVED') {
    add('APPROVED', 45, staff ? mod : null);
    if (e.approvals?.personalUse === 'APPROVED') add('PERSONAL_APPROVED', 46, staff ? mod : null);
    if (e.approvals?.personalUse === 'DENIED') add('PERSONAL_DENIED', 46, staff ? mod : null);
  }
  if (e.state === 'REJECTED') add('DENIED', 45, staff ? mod : null);
  if (e.tags?.length) add('RETAGGED', 60 * 6, owner, { detail: e.tags.join(', '), previous: '' });
  if (e.visibility === 'UNLISTED') add('VISIBILITY_CHANGED', 60 * 24, staff ? mod : null, { detail: 'UNLISTED', previous: 'PUBLIC' });
  if (e.visibility === 'PRIVATE') add('VISIBILITY_CHANGED', 60 * 24, owner, { detail: 'PRIVATE', previous: 'PUBLIC' });
  if (e.deleted) lines.push({ id: `${e.id}-DELETED`, kind: 'DELETED', at: e.deleted.at, actor: staff ? e.deleted.by : null, detail: null, previous: null });
  return lines.reverse();
}

/** `emoteLifecycle(emoteId, before, limit)`: a page; `next` is the last line's ID. */
export function lifecycleAnswer(e, v, staff) {
  const all = lifecycleOf(e, staff);
  const from = v.before ? all.findIndex((x) => x.id === v.before) + 1 : 0;
  const size = Math.min(100, Math.max(1, v.limit ?? 30));
  const entries = all.slice(from, from + size);
  return { data: { emoteLifecycle: { entries, next: from + size < all.length ? entries.at(-1)?.id ?? null : null } } };
}
