// Mock API: event sets (ADR 0044). See ../mock-api.mjs.
import { ME_SUMMARY } from './config.mjs';
import { ALL, MINE, member } from './emotes.mjs';
import { BADGES, C_IMAGES, PAINTS } from './cosmetics.mjs';
import { err } from './sets.mjs';
import { publicGoals } from './admin-events.mjs';

// Three sample events: a live one with an open claim window (not held yet, so Claim works), a live
// one without a claim that the mock account holds, and an ended one it holds too. Each has one
// fixed event set; the page and the profile read the same objects.
const T = '2026-11-20T12:00:00.000Z';
const setOf = (id, name, emotes, capacity) => ({ id, name, kind: 'EVENT', owner: null, capacity, capacityOverride: null, emotes, visibility: 'LISTED', listed: true,
  slotsUsed: emotes.length, createdAt: T, isDefault: false, isExtra: false, version: 0 });
const event = (id, slug, title, description, state, set, rest) => ({ id, slug, title, description, banner: C_IMAGES[2], state, claimFrom: null, claimUntil: null,
  claimRoleId: null, claimRoleName: null, set, badges: [], paints: [], createdAt: T, updatedAt: T, ...rest });

export const EVENTS = [
  event('01JD8XEVT000000000000000001', 'winter-games', 'Winter Games 2026', 'Cheer on your channel during the Winter Games. Claim the set while the window is open and keep it for good.', 'LIVE',
    setOf('01JD8XSET0000000000EVENTWIN', 'Winter Games', ALL.slice(80, 88).map((e) => member(e)), 20),
    { claimFrom: '2026-11-15T00:00:00.000Z', claimUntil: '2027-12-31T23:59:59.000Z', badges: [BADGES[2]], paints: [PAINTS[0]] }),
  event('01JD8XEVT000000000000000002', 'summer-cup', 'Summer Cup', 'Handed out by staff to everyone who joined the Summer Cup streams.', 'LIVE',
    setOf('01JD8XSET0000000000EVENTSUM', 'Summer Cup', ALL.slice(90, 95).map((e) => member(e)), 10),
    { badges: [BADGES[3]], paints: [] }),
  event('01JD8XEVT000000000000000003', 'launch-day', 'Launch Day', 'For the first people on cyex.tv. The event has ended; everyone who earned it keeps it.', 'ENDED',
    setOf('01JD8XSET0000000000EVENTLCH', 'Launch Day', MINE.slice(2, 6).map((e) => member(e)), 8),
    { badges: [], paints: [PAINTS[1]] }),
];
// Who holds what: the mock account holds two (newest earned first), with the date and the way.
const HELD = [
  { eventId: EVENTS[1].id, source: 'CODE', earnedAt: '2026-11-25T09:00:00.000Z' },
  { eventId: EVENTS[2].id, source: 'GRANT', earnedAt: '2026-11-12T09:00:00.000Z' },
];
const COUNTS = { [EVENTS[0].id]: 1204, [EVENTS[1].id]: 86, [EVENTS[2].id]: 412 };
const open = (e) => e.state === 'LIVE' && !!e.claimFrom && Date.now() >= Date.parse(e.claimFrom) && (!e.claimUntil || Date.now() <= Date.parse(e.claimUntil));
// The public sample events share the winter goals of the staff mock (admin-events.mjs): the first one
// shows them, the others have none. The mock account has gifted 7 months in the first.
const goalsOf = (e) => (e === EVENTS[0] ? publicGoals(eid1()) : []);
const eid1 = () => `01JD8XEVA${String(1).padStart(17, '0')}`;
const GIFTED = 7;
const out = (e, session) => ({ ...e, claimOpen: open(e), holderCount: COUNTS[e.id], held: session ? HELD.some((h) => h.eventId === e.id) : null, giftGoals: goalsOf(e) });
const progress = (e) => ({ gifts: Math.min(GIFTED, 9999), goals: goalsOf(e).map((g) => ({ goalId: `goal-${g.giftsNeeded}`, giftsNeeded: g.giftsNeeded, gifts: GIFTED, reached: GIFTED >= g.giftsNeeded })) });
const bySlug = (slug) => EVENTS.find((e) => e.slug === slug || e.id === slug);

/** The accountEventSets answer: only the mock account holds any. */
export const accountEventSets = (accountId, session) =>
  accountId === ME_SUMMARY.id || (session && accountId === 'me')
    ? HELD.map((h) => {
        const e = EVENTS.find((x) => x.id === h.eventId);
        return { event: { id: e.id, slug: e.slug, title: e.title, state: e.state }, set: e.set, source: h.source, earnedAt: h.earnedAt };
      })
    : [];

/** Answers `event(slug)`, `accountEventSets` and `claimEvent`; null when the operation asks for none of them. */
export function eventsAnswer(q, v, session) {
  const data = {};
  if (/\bevent\s*\(/.test(q) && !/query AdminEvent\b/.test(q)) {
    const e = bySlug(String(v.slug ?? ''));
    data.event = e && e.state !== 'DRAFT' ? out(e, session) : null;
  }
  if (/\bmyEventGiftProgress\s*\(/.test(q)) {
    if (!session) return err('Sign in to use this.', 'signed_out');
    const e = EVENTS.find((x) => x.id === v.eventId);
    data.myEventGiftProgress = e ? progress(e) : { gifts: 0, goals: [] };
  }
  if (/\baccountEventSets\s*\(/.test(q)) data.accountEventSets = accountEventSets(v.accountId, session);
  if (/\bclaimEvent\s*\(/.test(q)) {
    if (!session) return err('Sign in to use this.', 'signed_out');
    const e = EVENTS.find((x) => x.id === v.eventId);
    if (!e || e.state === 'DRAFT') return err('Not found.', 'not_found');
    if (HELD.some((h) => h.eventId === e.id)) return err('You already have this event set.', 'already_held');
    if (!open(e)) return err('The claim for this event is closed.', 'claim_closed');
    HELD.unshift({ eventId: e.id, source: 'CLAIM', earnedAt: new Date().toISOString() });
    COUNTS[e.id]++;
    data.claimEvent = out(e, session);
  }
  return Object.keys(data).length ? { data } : null;
}
