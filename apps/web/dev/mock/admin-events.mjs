// Mock API: admin events (ADR 0044). See ../mock-api.mjs.
import { ME_ID, ME_SUMMARY, OTHERS } from './config.mjs';
import { BADGES, C_IMAGES, PAINTS } from './cosmetics.mjs';
import { publicAccount } from './directory.mjs';
import { ALL } from './emotes.mjs';
import { err } from './sets.mjs';

// ---- Events and event sets: SAMPLE DATA ONLY ------------------------------------------------
// Three made-up events (a live one with holders, a draft, an ended one) and a few holders. The
// operations are recognised by name and read variables like the API's arguments ($state, $slug,
// $id, $input, $eventId, $accountId, $reason, $search, $page, $perPage). Reads and writes need
// the mock's staff mode (MOCK_ADMIN=1, or open /mock/admin once). Everything is built on first
// use: this file and the cosmetics and shop mocks import each other.
const T = '2026-11-20T10:00:00.000Z';
const SLUG = /^[a-z0-9]+(?:-+[a-z0-9]+)*$/;
/** The staff events have their own IDs, apart from the public sample events in events.mjs. */
export const eid = (n) => `01JD8XEVA${String(n).padStart(17, '0')}`;
let state = null;

function init() {
  const mk = (n, rest) => ({
    id: eid(n), description: 'Sample event (mock data)', claimFrom: null, claimUntil: null, claimRoleId: null, claimRoleName: null,
    capacity: 20, bannerImageId: null, badgeIds: [], paintIds: [], emoteIds: [], holders: [], createdAt: T, updatedAt: T, ...rest,
  });
  const people = [ME_SUMMARY, ...OTHERS];
  // adges and paints are the event's cosmetics this holder still has because of it.
  const holder = (i, source, by, at, badges = [], paints = []) => ({ accountId: people[i % people.length].id, source, reason: source === 'GRANT' ? 'Sample prize (mock data)' : null, grantedBy: by, grantedAt: at, badgeIds: badges, paintIds: paints });
  state = {
    events: [
      mk(1, { slug: 'winter-fest', title: 'Winter fest', state: 'LIVE', claimFrom: '2026-11-25T00:00:00.000Z', claimUntil: '2026-12-20T00:00:00.000Z',
        badgeIds: [BADGES[0].id], paintIds: [PAINTS[0].id], emoteIds: ALL.slice(0, 3).map((e) => e.id),
        holders: [holder(0, 'GRANT', ME_ID, '2026-11-26T09:00:00.000Z', [BADGES[0].id], [PAINTS[0].id]), holder(1, 'CLAIM', null, '2026-11-27T09:00:00.000Z', [BADGES[0].id]), holder(2, 'CODE', null, '2026-11-28T09:00:00.000Z'),
          holder(3, 'LIST', ME_ID, '2026-11-29T09:00:00.000Z')] }),
      mk(2, { slug: 'spring-bloom', title: 'Spring bloom (draft)', state: 'DRAFT', capacity: 12 }),
      mk(3, { slug: 'summer-2026', title: 'Summer 2026', state: 'ENDED', claimFrom: '2026-06-01T00:00:00.000Z', claimUntil: '2026-08-31T00:00:00.000Z',
        paintIds: [PAINTS[1].id], emoteIds: ALL.slice(3, 5).map((e) => e.id), holders: [holder(1, 'CLAIM', null, '2026-07-01T09:00:00.000Z')] }),
    ],
    seq: 10,
  };
  return state;
}
const events = () => (state ?? init()).events;

// ---- Gift goals (ADR 0053): what gifting subscriptions during an event unlocks ------------------
// Two seeded goals on the live "Winter fest" event; MOCK_GOALS=empty starts with none, MOCK_GOALS=fail
// makes the list fail. `reached` is a made-up count that follows no real gifts.
const GOALS_MODE = process.env.MOCK_GOALS ?? '';
let goals = null;
const goalList = () => {
  goals ??= GOALS_MODE === 'empty' ? [] : [
    { id: gid(1), eventId: eid(1), giftsNeeded: 3, countsFrom: '2026-11-25T00:00:00.000Z', countsUntil: '2026-12-20T00:00:00.000Z', note: 'First step', reached: 41, items: [{ kind: 'BADGE', id: BADGES[1].id }] },
    { id: gid(2), eventId: eid(1), giftsNeeded: 10, countsFrom: '2026-11-25T00:00:00.000Z', countsUntil: '2026-12-20T00:00:00.000Z', note: null, reached: 7, items: [{ kind: 'BADGE', id: BADGES[2].id }, { kind: 'PAINT', id: PAINTS[2].id }] },
  ];
  return goals;
};
const gid = (n) => `01JD8XGGL${String(n).padStart(17, '0')}`;
let goalSeq = 10;
const goalOut = (g) => ({ id: g.id, eventId: g.eventId, giftsNeeded: g.giftsNeeded, countsFrom: g.countsFrom, countsUntil: g.countsUntil, note: g.note, reached: g.reached,
  createdAt: T, updatedAt: T, items: g.items.map((i) => ({ kind: i.kind, id: i.id, name: (i.kind === 'BADGE' ? BADGES : PAINTS).find((c) => c.id === i.id)?.name ?? '',
    badge: i.kind === 'BADGE' ? (BADGES.find((c) => c.id === i.id) ?? null) : null, paint: i.kind === 'PAINT' ? (PAINTS.find((c) => c.id === i.id) ?? null) : null })) });
/** The public side: goals of an event without counts (events.mjs). */
export const publicGoals = (eventId) => goalList().filter((g) => g.eventId === eventId).sort((a, b) => a.giftsNeeded - b.giftsNeeded)
  .map((g) => ({ giftsNeeded: g.giftsNeeded, countsFrom: g.countsFrom, countsUntil: g.countsUntil, cosmetics: goalOut(g).items }));
function goalInput(i, eventId, exceptId) {
  const n = i?.giftsNeeded;
  if (!Number.isInteger(n) || n < 1 || n > 1000) return { error: err('Gifts needed must be between 1 and 1000 months.', 'bad_goal') };
  const from = Date.parse(i.countsFrom), until = Date.parse(i.countsUntil);
  if (Number.isNaN(from) || Number.isNaN(until)) return { error: err('Timestamps must be in RFC 3339 format.', 'bad_time') };
  if (until <= from) return { error: err('Counting must end after it starts.', 'bad_goal') };
  if ((i.note ?? '').length > 200) return { error: err('Keep the note under 200 characters.', 'bad_note') };
  const items = [];
  for (const it of i.items ?? []) {
    if (!(it.kind === 'BADGE' ? BADGES : PAINTS).some((c) => c.id === it.id)) return { error: err('Not found.', 'not_found') };
    if (!items.some((x) => x.kind === it.kind && x.id === it.id)) items.push({ kind: it.kind, id: it.id });
  }
  if (items.length > 20) return { error: err('A gift goal holds up to 20 badges and paints.', 'too_many') };
  if (goalList().some((g) => g.eventId === eventId && g.id !== exceptId && g.giftsNeeded === n)) return { error: err('This event has a gift goal for that many gifts already.', 'goal_taken') };
  if (goalList().some((g) => g.id !== exceptId && g.items.some((x) => items.some((y) => y.kind === x.kind && y.id === x.id)))) return { error: err('One of those cosmetics is in another gift goal.', 'cosmetic_in_goal') };
  return { n, countsFrom: i.countsFrom, countsUntil: i.countsUntil, note: i.note?.trim() || null, items };
}
const find = (key) => events().find((e) => e.id === key || e.slug === key);

/** Whether an event ID exists (the code batch mock checks its `eventIds`). */
export const eventExists = (id) => events().some((e) => e.id === id);
/** The event's title, for tests and other mocks. */
/** Taking one badge or paint back (
evokeCosmetic) also drops it from that account's event holds. */
export function dropEventCosmetic(accountId, kind, cosmeticId) {
  const key = kind === 'BADGE' ? 'badgeIds' : 'paintIds';
  let dropped = false;
  for (const e of events()) {
    for (const h of e.holders) {
      if (h.accountId === accountId && h[key]?.includes(cosmeticId)) {
        h[key] = h[key].filter((id) => id !== cosmeticId);
        dropped = true;
      }
    }
  }
  return dropped;
}

export const eventTitle = (id) => find(id)?.title ?? null;

const out = (e) => ({
  id: e.id, slug: e.slug, title: e.title, description: e.description, banner: e.bannerImageId ? (C_IMAGES.find((i) => i.id === e.bannerImageId) ?? null) : null, state: e.state, claimFrom: e.claimFrom, claimUntil: e.claimUntil,
  claimRoleId: e.claimRoleId, claimRoleName: e.claimRoleName, claimOpen: e.state === 'LIVE' && !!e.claimFrom, holderCount: e.holders.length, held: false,
  createdAt: e.createdAt, updatedAt: e.updatedAt,
  set: {
    id: `01JD8XEVS${e.id.slice(9)}`, name: e.title, kind: 'EVENT', owner: null, capacity: e.capacity, capacityOverride: null, slotsUsed: e.emoteIds.length,
    visibility: 'LISTED', listed: true, createdAt: e.createdAt, isDefault: false, isExtra: false, version: 1,
    emotes: e.emoteIds.map((id) => ALL.find((x) => x.id === id)).filter(Boolean).map((x) => ({ name: x.name, zeroWidth: false, addedBy: ME_ID, addedAt: T, emote: x })),
  },
  badges: BADGES.filter((b) => e.badgeIds.includes(b.id)), paints: PAINTS.filter((p) => e.paintIds.includes(p.id)),
});

const forbidden = (perm) => err(`Requires ${perm}.`, 'forbidden');
const checkCosmetics = (b, p) => (b ?? []).every((id) => BADGES.some((x) => x.id === id)) && (p ?? []).every((id) => PAINTS.some((x) => x.id === id));
/** A picture ID the catalog knows (the banner is any badge or paint picture); '' or nothing is none. */
const bannerOk = (id) => !id || C_IMAGES.some((i) => i.id === id);
const dayOrNull = (s) => (s === '' || s == null ? null : s);
const person = (id) => publicAccount(id) ?? { id, displayName: id, avatar: null };

// The signed-in operations of this area, by operation name: null when the operation is not here.
export function signedInAdminEvents(op, body, v, ADMIN) {
  switch (op) {
    case 'AdminEvents': {
      if (!ADMIN) return forbidden('events.view or events.grant');
      const rows = events().filter((e) => !v.state || e.state === v.state).slice().reverse();
      return { data: { events: rows.map(out) } };
    }
    case 'AdminEvent': {
      if (!ADMIN) return forbidden('events.view or events.grant');
      const e = find(v.slug);
      return { data: { event: e ? out(e) : null } };
    }
    case 'CreateEvent': {
      if (!ADMIN) return forbidden('events.edit');
      const i = v.input ?? {};
      const title = String(i.title ?? '').trim();
      if (!title || title.length > 64) return err('Titles are 1 to 64 characters.', 'bad_name');
      if (!SLUG.test(i.slug ?? '') || i.slug.length > 48) return err('Use 1 to 48 lowercase letters, digits and dashes.', 'bad_slug');
      if (find(i.slug)) return err('Another event uses that address.', 'slug_taken');
      if (i.claimFrom && i.claimUntil && Date.parse(i.claimUntil) <= Date.parse(i.claimFrom)) return err('The window must end after it starts.', 'bad_time');
      const capacity = i.capacity ?? 20;
      if (!Number.isInteger(capacity) || capacity < 1 || capacity > 100) return err('The set holds 1 to 100 emotes.', 'bad_capacity');
      if (!checkCosmetics(i.badgeIds, i.paintIds)) return err('Pick existing badges and paints.', 'bad_cosmetics');
      if (!bannerOk(i.bannerImageId)) return err('That picture doesn’t exist.', 'bad_image');
      const now = new Date().toISOString();
      const e = { id: eid(++state.seq), slug: i.slug, title, description: i.description ?? '', state: 'DRAFT', claimFrom: dayOrNull(i.claimFrom), claimUntil: dayOrNull(i.claimUntil),
        claimRoleId: i.claimRoleId ?? null, claimRoleName: i.claimRoleId ? 'Role' : null, capacity, bannerImageId: i.bannerImageId || null, badgeIds: i.badgeIds ?? [], paintIds: i.paintIds ?? [],
        emoteIds: [], holders: [], createdAt: now, updatedAt: now };
      events().push(e);
      return { data: { createEvent: out(e) } };
    }
    case 'UpdateEvent': {
      if (!ADMIN) return forbidden('events.edit');
      const e = find(v.id);
      if (!e) return err('Not found.', 'not_found');
      const i = v.input ?? {};
      if (i.slug != null && (!SLUG.test(i.slug) || i.slug.length > 48)) return err('Use 1 to 48 lowercase letters, digits and dashes.', 'bad_slug');
      if (i.slug != null && events().some((x) => x.id !== e.id && x.slug === i.slug)) return err('Another event uses that address.', 'slug_taken');
      if (i.title != null && (!i.title.trim() || i.title.trim().length > 64)) return err('Titles are 1 to 64 characters.', 'bad_name');
      const from = i.claimFrom !== undefined ? dayOrNull(i.claimFrom) : e.claimFrom;
      const until = i.claimUntil !== undefined ? dayOrNull(i.claimUntil) : e.claimUntil;
      if (from && until && Date.parse(until) <= Date.parse(from)) return err('The window must end after it starts.', 'bad_time');
      if (i.state != null) {
        const ok = (e.state === 'DRAFT' && (i.state === 'LIVE' || i.state === 'ENDED')) || (e.state === 'LIVE' && i.state === 'ENDED') || i.state === e.state;
        if (!ok) return err('An event goes from draft to live to ended.', 'bad_event_state');
      }
      if (!checkCosmetics(i.badgeIds, i.paintIds)) return err('Pick existing badges and paints.', 'bad_cosmetics');
      if (!bannerOk(i.bannerImageId)) return err('That picture doesn’t exist.', 'bad_image');
      if (i.bannerImageId !== undefined) e.bannerImageId = i.bannerImageId || null;
      if (i.title != null) e.title = i.title.trim();
      if (i.slug != null) e.slug = i.slug;
      if (i.description != null) e.description = i.description;
      e.claimFrom = from;
      e.claimUntil = until;
      if (i.claimRoleId !== undefined) { e.claimRoleId = i.claimRoleId || null; e.claimRoleName = i.claimRoleId ? 'Role' : null; }
      if (i.state != null) e.state = i.state;
      if (i.badgeIds != null) e.badgeIds = i.badgeIds;
      if (i.paintIds != null) e.paintIds = i.paintIds;
      e.updatedAt = new Date().toISOString();
      return { data: { updateEvent: out(e) } };
    }
    case 'DeleteEvent': {
      if (!ADMIN) return forbidden('events.delete');
      const e = find(v.id);
      if (!e) return err('Not found.', 'not_found');
      if (e.holders.length) return err('People hold this event’s set.', 'event_has_holders');
      events().splice(events().indexOf(e), 1);
      return { data: { deleteEvent: true } };
    }
    case 'GrantEventSet': {
      if (!ADMIN) return forbidden('events.grant');
      const e = find(v.eventId);
      if (!e) return err('Not found.', 'not_found');
      if (!publicAccount(v.accountId)) return err('Not found.', 'not_found');
      if (e.holders.some((h) => h.accountId === v.accountId)) return { data: { grantEventSet: false } };
      e.holders.unshift({ accountId: v.accountId, source: 'GRANT', reason: v.reason ?? null, grantedBy: ME_ID, grantedAt: new Date().toISOString() });
      return { data: { grantEventSet: true } };
    }
    case 'GrantEventSetList': {
      if (!ADMIN) return forbidden('events.grant');
      const e = find(v.eventId);
      if (!e) return err('Not found.', 'not_found');
      const users = [...new Set(v.input?.users ?? [])];
      if (users.length > 1000) return err('Give up to 1.000 at a time.', 'bad_batch');
      const people = [ME_SUMMARY, ...OTHERS];
      const granted = [], already = [], notFound = [];
      for (const u of users) {
        const hit = people.find((p) => p.displayName.toLowerCase() === String(u).replace(/^@/, '').toLowerCase() || p.id === u);
        if (!hit) notFound.push(u);
        else if (e.holders.some((h) => h.accountId === hit.id)) already.push(u);
        else {
          granted.push(u);
          e.holders.unshift({ accountId: hit.id, source: 'LIST', reason: v.input?.reason ?? null, grantedBy: ME_ID, grantedAt: new Date().toISOString() });
        }
      }
      return { data: { grantEventSetList: { granted, already, notFound, refused: [] } } };
    }
    case 'RevokeEventSet': {
      if (!ADMIN) return forbidden('events.grant');
      const e = find(v.eventId);
      if (!e) return err('Not found.', 'not_found');
      const at = e.holders.findIndex((h) => h.accountId === v.accountId);
      if (at < 0) return { data: { revokeEventSet: false } };
      e.holders.splice(at, 1);
      return { data: { revokeEventSet: true } };
    }
    case 'RevokeEventEverything': {
      if (!ADMIN) return forbidden('events.revoke');
      const e = find(v.eventId);
      if (!e) return err('Not found.', 'not_found');
      const at = e.holders.findIndex((h) => h.accountId === v.accountId);
      if (at < 0) return { data: { revokeEventEverything: { set: false, badgeIds: [], paintIds: [] } } };
      const [h] = e.holders.splice(at, 1);
      return { data: { revokeEventEverything: { set: true, badgeIds: h.badgeIds ?? [], paintIds: h.paintIds ?? [] } } };
    }
    case 'EventHolders': {
      if (!ADMIN) return forbidden('events.view or events.grant');
      const e = find(v.eventId);
      if (!e) return err('Not found.', 'not_found');
      const q = String(v.search ?? '').trim().toLowerCase();
      const rows = e.holders.filter((h) => !q || person(h.accountId).displayName.toLowerCase().includes(q));
      const per = Math.min(100, Math.max(1, v.perPage ?? 25));
      const page = Math.max(1, v.page ?? 1);
      return { data: { eventHolders: { total: rows.length, items: rows.slice((page - 1) * per, page * per).map((h) => ({
        account: person(h.accountId), source: h.source, reason: h.reason, grantedBy: h.grantedBy ? person(h.grantedBy) : null, grantedAt: h.grantedAt,
        badgeIds: h.badgeIds ?? [], paintIds: h.paintIds ?? [] })) } } };
    }
    case 'EventGiftGoals': {
      if (!ADMIN) return forbidden('events.gift_goals');
      if (GOALS_MODE === 'fail') return err('The server had a problem. Try again.', 'internal');
      if (!find(v.eventId)) return { data: { eventGiftGoals: [] } };
      return { data: { eventGiftGoals: goalList().filter((g) => g.eventId === v.eventId).sort((a, b) => a.giftsNeeded - b.giftsNeeded).map(goalOut) } };
    }
    case 'CreateEventGiftGoal': {
      if (!ADMIN) return forbidden('events.gift_goals');
      if (!find(v.eventId)) return err('Not found.', 'not_found');
      const g = goalInput(v.input, v.eventId, null);
      if (g.error) return g.error;
      const row = { id: gid(++goalSeq), eventId: v.eventId, giftsNeeded: g.n, countsFrom: g.countsFrom, countsUntil: g.countsUntil, note: g.note, reached: 0, items: g.items };
      goalList().push(row);
      return { data: { createEventGiftGoal: goalOut(row) } };
    }
    case 'UpdateEventGiftGoal': {
      if (!ADMIN) return forbidden('events.gift_goals');
      const row = goalList().find((x) => x.id === v.id);
      if (!row) return err('Not found.', 'not_found');
      const g = goalInput(v.input, row.eventId, row.id);
      if (g.error) return g.error;
      Object.assign(row, { giftsNeeded: g.n, countsFrom: g.countsFrom, countsUntil: g.countsUntil, note: g.note, items: g.items });
      return { data: { updateEventGiftGoal: goalOut(row) } };
    }
    case 'DeleteEventGiftGoal': {
      if (!ADMIN) return forbidden('events.gift_goals');
      const at = goalList().findIndex((x) => x.id === v.id);
      if (at < 0) return { data: { deleteEventGiftGoal: false } };
      goalList().splice(at, 1);
      return { data: { deleteEventGiftGoal: true } };
    }
    default:
      return null;
  }
}
