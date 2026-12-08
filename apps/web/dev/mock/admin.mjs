// Mock API: admin. See ../mock-api.mjs.
import { ME_ID, OWNERS } from './config.mjs';

// Restrictions: what holds now (with ends) and every one placed, newest first.
export const STATUS = {};
export const RESTRICTIONS = {};
export const statusOf = (id) => {
  const st = STATUS[id] ?? {};
  const now = Date.now();
  const live = (on, until) => !!on && (!until || Date.parse(until) > now);
  const out = { id, uploadsBlocked: live(st.uploadsBlocked, st.uploadsBlockedUntil), ticketsBlocked: live(st.ticketsBlocked, st.ticketsBlockedUntil), bugReportsBlocked: live(st.bugReportsBlocked, st.bugReportsBlockedUntil), blocked: live(st.blocked, st.blockedUntil) };
  out.uploadsBlockedUntil = out.uploadsBlocked ? st.uploadsBlockedUntil ?? null : null;
  out.ticketsBlockedUntil = out.ticketsBlocked ? st.ticketsBlockedUntil ?? null : null;
  out.bugReportsBlockedUntil = out.bugReportsBlocked ? st.bugReportsBlockedUntil ?? null : null;
  out.blockedUntil = out.blocked ? st.blockedUntil ?? null : null;
  return out;
};

// One account (quietoak) with a history to look at: a timed hold running, one that ran out, one lifted
// early by staff, and a permanent one that was lifted.
{
  const H = 3_600_000;
  const at = (ms) => new Date(Date.now() + ms).toISOString();
  const quiet = OWNERS[1].id;
  const by = OWNERS[2].id;
  RESTRICTIONS[quiet] = [
    { id: 'RSEED4', kind: 'UPLOADS', reason: 'Re-uploading removed emotes after a warning.', endsAt: at(52 * H), createdBy: ME_ID, createdAt: at(-20 * H), liftedAt: null, liftedBy: null, active: true },
    { id: 'RSEED3', kind: 'TICKETS', reason: 'Filed the same report eleven times in a row.', endsAt: at(-30 * 24 * H + 7 * 24 * H), createdBy: by, createdAt: at(-30 * 24 * H), liftedAt: null, liftedBy: null, active: false },
    { id: 'RSEED2', kind: 'ACCOUNT', reason: 'Account shared with someone else; blocked until they confirm.', endsAt: at(-60 * 24 * H + 14 * 24 * H), createdBy: ME_ID, createdAt: at(-60 * 24 * H), liftedAt: at(-55 * 24 * H), liftedBy: by, active: false },
    { id: 'RSEED1', kind: 'UPLOADS', reason: 'Offensive upload names.', endsAt: null, createdBy: by, createdAt: at(-90 * 24 * H), liftedAt: at(-80 * 24 * H), liftedBy: ME_ID, active: false },
  ];
  STATUS[quiet] = { uploadsBlocked: true, uploadsBlockedUntil: RESTRICTIONS[quiet][0].endsAt };
}
export const HOLD_FIELD = { UPLOADS: 'uploadsBlocked', TICKETS: 'ticketsBlocked', BUG_REPORTS: 'bugReportsBlocked', ACCOUNT: 'blocked' };

export const AUDIT = Array.from({ length: 64 }, (_, i) => ({
  id: '01JD8XAUD' + String(1000 - i).padStart(17, '0'), actorId: i % 5 === 0 ? null : i % 3 === 0 ? OWNERS[1].id : ME_ID,
  action: ['emote.approved', 'set.editor_added', 'role.updated', 'account.restricted'][i % 4],
  targetKind: ['emote', 'set', 'role', 'account'][i % 4],
  targetId: i % 4 === 3 ? OWNERS[1 + (i % 3)].id : '01JD8X' + String(i).padStart(20, '0'),
  before: i % 4 === 3 ? JSON.stringify({ uploads_blocked: false, blocked: false }) : null,
  after: JSON.stringify({ state: 'APPROVED', n: i }), createdAt: new Date(Date.UTC(2026, 10, 16, 22, 0, 0) - i * 600_000).toISOString(),
}));
