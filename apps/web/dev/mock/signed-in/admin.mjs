// Mock API: signed in/admin. See ../mock-api.mjs.
import { ME_ID, ME_SUMMARY, OTHERS } from '../config.mjs';
import { IDENTITIES } from '../account.mjs';
import { rolesOf } from '../roles.mjs';
import { AUDIT, HOLD_FIELD, RESTRICTIONS, STATUS, statusOf } from '../admin.mjs';
import { ALL_FLAG, BADGES, C_GRANTS, PAINTS, addSubscription } from '../cosmetics.mjs';
import { STAFF_NOTES, graphOf } from '../entitlements.mjs';
import { publicAccount } from '../directory.mjs';
import { err } from '../sets.mjs';

// Possible alts and IP restrictions (ADR 0097).
const IP_RESTRICTIONS = [
  { id: 'IPR1', address: '198.51.100.24', kind: 'NEW_ACCOUNTS', reason: 'Twelve throwaway accounts in one evening.', endsAt: null, createdAt: '2026-12-20T18:04:00.000Z', createdBy: ME_ID },
];
const ADDRESSES = [
  { address: '203.0.113.7', firstSeenAt: '2026-11-02T09:12:00.000Z', lastSeenAt: '2026-12-26T08:40:00.000Z', accounts: 3 },
  { address: '2001:db8:1:2::/64', firstSeenAt: '2026-12-01T19:30:00.000Z', lastSeenAt: '2026-12-24T21:05:00.000Z', accounts: 1 },
  { address: '198.51.100.24', firstSeenAt: '2026-12-19T17:00:00.000Z', lastSeenAt: '2026-12-20T18:00:00.000Z', accounts: 14 },
];
const runningIps = () => IP_RESTRICTIONS.filter((r) => !r.endsAt || Date.parse(r.endsAt) > Date.now());

// Days staff gave per account (grantSubscription), as the periods the account page lists.
const GIVEN_DAYS = new Map();

// Payments of the renewing subscription (Polar) per account, made on first look: the first
// payment two months ago and a renewal last month. A staff refund marks one requested; the mock
// "webhook" (the next read after 8 seconds) marks it refunded, as Polar's order.refunded would.
const SUB_PAYMENTS = new Map();
const REFUND_SETTLES_MS = 8000;
function subPaymentsOf(accountId) {
  if (!SUB_PAYMENTS.has(accountId)) {
    const day = 86400000;
    const at = (days) => new Date(Date.now() - days * day).toISOString();
    const row = (n, reason, days) => ({ provider: n === 1 ? 'polar' : 'stripe', polarOrderId: `mockord-${accountId}-${n}`, polarSubscriptionId: `mocksub-${accountId}`, amountCents: 299, currency: 'EUR',
      billingReason: reason, granted: true, status: 'PAID', paidAt: at(days), refundRequestedAt: null, refundedAt: null });
    SUB_PAYMENTS.set(accountId, [row(2, 'subscription_cycle', 30), row(1, 'subscription_create', 60)]);
  }
  const list = SUB_PAYMENTS.get(accountId);
  for (const p of list) {
    if (p.status === 'REFUND_REQUESTED' && Date.now() - Date.parse(p.refundRequestedAt) > REFUND_SETTLES_MS) Object.assign(p, { status: 'REFUNDED', refundedAt: new Date().toISOString() });
  }
  return list;
}

// Gifted subscriptions (ADR 0053) per account, made on first look: one it bought and named, one it
// got anonymously (staff see the buyer), one that was paid but could not be delivered (the
// recipient's account is gone), one that ran out unpaid and one already refunded. A refund works as
// the payments' does: requested now, refunded by the "webhook" on the next read after 8 seconds.
const SUB_GIFTS = new Map();
function subGiftsOf(accountId) {
  if (!SUB_GIFTS.has(accountId)) {
    const day = 86400000;
    const at = (days) => new Date(Date.now() - days * day).toISOString();
    const other = OTHERS.find((o) => o.id !== accountId) ?? OTHERS[0];
    const party = (a) => (a ? { id: a.id, displayName: a.displayName, login: a.displayName.toLowerCase().slice(0, 30), platform: 'TWITCH', avatar: a.avatar } : null);
    const me = party(accountId === ME_ID ? ME_SUMMARY : OTHERS.find((o) => o.id === accountId) ?? OTHERS[0]);
    const row = (n, f) => ({ id: `mockgift-${accountId}-${n}`, kind: 'MONTH', provider: 'stripe', buyer: me, recipient: party(other), anonymous: false, status: 'PAID', amountCents: 399, currency: 'USD',
      polarOrderId: `mockgiftord-${accountId}-${n}`, checkoutId: `mockgiftco-${accountId}-${n}`, createdAt: at(20), paidAt: at(20), refundRequestedAt: null, refundedAt: null, ...f });
    SUB_GIFTS.set(accountId, [
      row(1, {}),
      row(2, { kind: 'YEAR', provider: 'polar', buyer: party(other), recipient: me, anonymous: true, amountCents: 3990, createdAt: at(45), paidAt: at(45) }),
      row(3, { status: 'UNDELIVERABLE', recipient: null, createdAt: at(60), paidAt: at(60) }),
      row(4, { status: 'EXPIRED', amountCents: null, currency: null, polarOrderId: null, paidAt: null, createdAt: at(75) }),
      row(5, { status: 'REFUNDED', createdAt: at(90), paidAt: at(90), refundRequestedAt: at(88), refundedAt: at(88) }),
    ]);
  }
  const list = SUB_GIFTS.get(accountId);
  for (const g of list) {
    if (g.refundRequestedAt && g.status !== 'REFUNDED' && Date.now() - Date.parse(g.refundRequestedAt) > REFUND_SETTLES_MS) Object.assign(g, { status: 'REFUNDED', refundedAt: new Date().toISOString() });
  }
  return list;
}

// The signed-in operations of this area, by operation name: null when the operation is not here.
// The AVIF clean-up the worker runs in batches: one at a time, as the API allows.
let avifBackfillStarted = false;
export function signedInAdmin(op, body, v, ADMIN) {
  switch (op) {
    case 'StartAvifBackfill':
      if (!ADMIN) return err('Requires site.backfill.', 'forbidden');
      if (avifBackfillStarted) return err('The AVIF backfill is already queued or running.', 'avif_backfill_running');
      avifBackfillStarted = true;
      return { data: { startAvifBackfill: '1' } };
    case 'AdminAccount': {
      const a = publicAccount(v.accountId);
      if (!ADMIN) return err('Requires users.view or users.restrict.', 'forbidden');
      if (!a) return err('Not found.', 'not_found');
      const st = statusOf(a.id);
      const idn = (platform, n) => ({ platform, platformUserId: '5550' + a.id.slice(-3) + n, login: a.displayName.toLowerCase(), displayName: a.displayName, avatar: a.avatar });
      return { data: { adminAccount: { ...a, createdAt: '2026-10-02T09:30:00.000Z', ...st, identities: a.id === ME_ID ? IDENTITIES : [idn('TWITCH', 1), ...(a.id.endsWith('NORA') ? [idn('KICK', 2)] : [])] } } };
    }
    case 'User': {
      const a = [...OTHERS, ME_SUMMARY].find((o) => o.displayName === v.login);
      return { data: { channelByLogin: a ? { platform: v.platform, platformChannelId: '5550' + a.id.slice(-3), login: v.login, account: a } : null } };
    }
    case 'UserDetails': {
      return { data: { ...(v.status ? { accountStatus: statusOf(v.accountId) } : {}), ...(v.roles ? { accountRoles: rolesOf(v.accountId) } : {}) } };
    }
    case 'PlaceRestriction': {
      if (v.accountId === ME_ID) return err('The owner’s account can’t be restricted.', 'owner_protected');
      const reason = (v.input.reason ?? '').trim();
      if (!reason) return err('Give a reason of 1 to 500 characters.', 'bad_reason');
      if (v.input.until && Date.parse(v.input.until) <= Date.now()) return err('The end has to be in the future.', 'bad_time');
      const f = HOLD_FIELD[v.input.kind];
      const now = new Date().toISOString();
      const list = (RESTRICTIONS[v.accountId] ??= []);
      for (const r of list) if (r.kind === v.input.kind && r.active) Object.assign(r, { active: false, liftedAt: now, liftedBy: ME_ID });
      list.unshift({ id: 'RS' + Date.now(), kind: v.input.kind, reason, endsAt: v.input.until ?? null, createdBy: ME_ID, createdAt: now, liftedAt: null, liftedBy: null, active: true });
      Object.assign((STATUS[v.accountId] ??= {}), { [f]: true, [f + 'Until']: v.input.until ?? null });
      return { data: { placeRestriction: statusOf(v.accountId) } };
    }
    case 'LiftRestriction': {
      const f = HOLD_FIELD[v.kind];
      const now = new Date().toISOString();
      for (const r of RESTRICTIONS[v.accountId] ?? []) if (r.kind === v.kind && r.active) Object.assign(r, { active: false, liftedAt: now, liftedBy: ME_ID });
      Object.assign((STATUS[v.accountId] ??= {}), { [f]: false, [f + 'Until']: null });
      return { data: { liftRestriction: statusOf(v.accountId) } };
    }
    case 'StaffNotes':
      return { data: { staffNotes: STAFF_NOTES[v.accountId] ?? [] } };
    case 'AddStaffNote': {
      const body = (v.body ?? '').trim();
      if (!body || body.length > 2000) return err('Notes are 1 to 2000 characters.', 'bad_note');
      const n = { id: 'NOTE' + Date.now(), authorId: ME_ID, body, createdAt: new Date().toISOString() };
      (STAFF_NOTES[v.accountId] ??= []).unshift(n);
      return { data: { addStaffNote: n } };
    }
    case 'DeleteStaffNote': {
      for (const list of Object.values(STAFF_NOTES)) {
        const i = list.findIndex((n) => n.id === v.id);
        if (i >= 0) { list.splice(i, 1); return { data: { deleteStaffNote: true } }; }
      }
      return { data: { deleteStaffNote: false } };
    }
    case 'LinkedAccounts': {
      const others = OTHERS.filter((o) => o.id !== v.accountId).slice(0, 3);
      const link = (o, confidence, reasons, flags = {}) => ({ account: { id: o.id, displayName: o.displayName }, confidence, reasons, createdAt: '2026-12-19T17:02:00.000Z', blocked: false, uploadsBlocked: false, deleted: false, ...flags });
      const reason = (kind, lastSeenAt, more = {}) => ({ kind, address: null, sameDevice: false, accounts: null, lastSeenAt, ...more });
      return { data: { linkedAccounts: [
        ...(others[0] ? [link(others[0], 'STRONG', [reason('BROWSER', '2026-12-26T08:40:00.000Z'), reason('ADDRESS', '2026-12-26T08:40:00.000Z', { address: '203.0.113.7', sameDevice: true, accounts: 3 })], { blocked: true })] : []),
        ...(others[1] ? [link(others[1], 'LIKELY', [reason('ADDRESS', '2026-12-22T11:10:00.000Z', { address: '203.0.113.7', sameDevice: true, accounts: 3 })])] : []),
        ...(others[2] ? [link(others[2], 'POSSIBLE', [reason('ADDRESS', '2026-12-20T18:00:00.000Z', { address: '198.51.100.24', accounts: 14 })], { uploadsBlocked: true })] : []),
      ] } };
    }
    case 'AccountAddresses':
      return { data: { accountAddresses: ADDRESSES.map((a) => ({ ...a, restrictions: runningIps().filter((r) => r.address === a.address) })) } };
    case 'IpRestrictions':
      return { data: { ipRestrictions: runningIps() } };
    case 'PlaceIpRestriction': {
      const { address, kind, until, reason } = v.input;
      if (/^(10|127|192\.168)\.|\s/.test(address)) return err('Enter one public IP address, like 203.0.113.7 or 2001:db8:1:2::/64.', 'bad_address');
      const i = IP_RESTRICTIONS.findIndex((r) => r.address === address && r.kind === kind);
      if (i >= 0) IP_RESTRICTIONS.splice(i, 1);
      const r = { id: 'IPR' + Date.now(), address, kind, reason, endsAt: until ?? null, createdAt: new Date().toISOString(), createdBy: ME_ID };
      IP_RESTRICTIONS.unshift(r);
      return { data: { placeIpRestriction: r } };
    }
    case 'LiftIpRestriction': {
      const i = IP_RESTRICTIONS.findIndex((r) => r.id === v.id);
      if (i >= 0) IP_RESTRICTIONS.splice(i, 1);
      return { data: { liftIpRestriction: i >= 0 } };
    }
    case 'AccountSessions': {
      if (statusOf(v.accountId).blocked) return { data: { accountSessions: [] } };
      return { data: { accountSessions: [
        { id: 'SESS1', kind: 'SITE', device: 'Firefox on Windows', createdAt: '2026-11-15T10:00:00.000Z', lastSeenAt: '2026-11-19T08:30:00.000Z', expiresAt: '2026-12-15T10:00:00.000Z' },
        { id: 'SESS2', kind: 'APP', device: 'cyex deck', createdAt: '2026-11-01T18:00:00.000Z', lastSeenAt: '2026-11-18T22:10:00.000Z', expiresAt: '2027-01-30T18:00:00.000Z' },
      ] } };
    }
    case 'AccountSubscriptions':
      return { data: { accountSubscriptions: GIVEN_DAYS.get(v.accountId) ?? [] } };
    case 'GrantSubscription': {
      if (!ADMIN) return err('Requires subscriptions.grant.', 'forbidden');
      if (!Number.isInteger(v.days) || v.days < 1 || v.days > 3650) return err('Give 1 to 3.650 days.', 'bad_days');
      const reason = typeof v.reason === 'string' ? v.reason.trim() : '';
      if (!reason || reason.length > 500) return err('Enter a reason between 1 and 500 characters.', 'bad_reason');
      if (!publicAccount(v.accountId)) return err('That account was not found.', 'not_found');
      const list = GIVEN_DAYS.get(v.accountId) ?? [];
      const day = 86400000;
      // After any time already queued.
      const from = list.reduce((t, p) => Math.max(t, Date.parse(p.endsAt)), Date.now());
      if ((from - Date.now()) / day + v.days > 3650) return err('They already have the most time that can be queued.', 'subscription_limit_reached');
      const period = { id: `mockperiod-${v.accountId}-${list.length + 1}`, plan: 'MONTHLY', state: from > Date.now() ? 'FUTURE' : 'CURRENT', startsAt: new Date(from).toISOString(), endsAt: new Date(from + v.days * day).toISOString(), source: 'staff' };
      GIVEN_DAYS.set(v.accountId, [...list, period]);
      if (v.accountId === ME_ID) addSubscription(ME_ID, v.days);
      return { data: { grantSubscription: period } };
    }
    case 'AccountSubscriptionPayments':
      if (!ADMIN) return err('Requires billing.view, subscriptions.manage or shop.orders.', 'forbidden');
      return { data: { accountSubscriptionPayments: subPaymentsOf(v.accountId).map((p) => ({ ...p })) } };
    case 'RefundSubscriptionPayment': {
      if (!ADMIN) return err('Requires subscriptions.refund.', 'forbidden');
      const reason = typeof v.reason === 'string' ? v.reason.trim() : '';
      if (!reason || reason.length > 500) return err('Enter a reason between 1 and 500 characters.', 'bad_reason');
      const m = /^mockord-(.+)-\d+$/.exec(String(v.polarOrderId ?? ''));
      const p = m ? subPaymentsOf(m[1]).find((x) => x.polarOrderId === v.polarOrderId) : null;
      if (!p) return err('Not found.', 'not_found');
      if (p.status === 'REFUNDED') return err('This payment has already been refunded.', 'already_refunded');
      if (p.status === 'REFUND_REQUESTED') return err('A refund of this payment is under way already.', 'refund_in_progress');
      Object.assign(p, { status: 'REFUND_REQUESTED', refundRequestedAt: new Date().toISOString() });
      return { data: { refundSubscriptionPayment: { ...p } } };
    }
    case 'AccountSubscriptionGifts':
      if (!ADMIN) return err('Requires billing.view, subscriptions.manage or shop.orders.', 'forbidden');
      return { data: { accountSubscriptionGifts: subGiftsOf(v.accountId).map((g) => ({ ...g })) } };
    case 'RefundSubscriptionGift': {
      if (!ADMIN) return err('Requires subscriptions.refund.', 'forbidden');
      const reason = typeof v.reason === 'string' ? v.reason.trim() : '';
      if (!reason || reason.length > 500) return err('Enter a reason between 1 and 500 characters.', 'bad_reason');
      const m = /^mockgift-(.+)-\d+$/.exec(String(v.giftId ?? ''));
      const g = m ? subGiftsOf(m[1]).find((x) => x.id === v.giftId) : null;
      if (!g || !g.polarOrderId) return err('There is no paid gift with that ID to refund.', 'no_gift');
      if (g.status === 'REFUNDED') return err('This gift has already been refunded.', 'already_refunded');
      if (g.refundRequestedAt) return err('A refund of this gift is under way already.', 'refund_in_progress');
      g.refundRequestedAt = new Date().toISOString();
      return { data: { refundSubscriptionGift: { ...g } } };
    }
    case 'AccountSubscriptionBilling':
      return { data: { accountSubscriptionBilling: { available: true, state: 'NONE', paidUntil: null, renewsAt: null, canManage: false, trial: false } } };
    case 'EntitlementGraph':
      // The staff-given badges and paints are the cosmetics grants the mock keeps (grant and revoke change them).
      const given = C_GRANTS.filter((g) => g.accountId === v.accountId).map((g) => ({ kind: g.kind, itemId: g.cosmeticId,
        itemName: (g.kind === 'BADGE' ? BADGES : PAINTS).find((c) => c.id === g.cosmeticId)?.name ?? g.cosmeticId, accountId: g.accountId, source: 'STAFF',
        reason: g.reason, grantedBy: g.grantedBy?.id ?? null, grantedAt: g.grantedAt, orderId: null, orderName: null, orderStatus: null, codeBatchId: null,
        codeBatchName: null, revokedAt: null, revokedBy: null, revokeReason: null, active: true }));
      // "All cosmetics" adds the rest of the catalogue as one computed source.
      const flag = ALL_FLAG.get(v.accountId);
      const held = new Set(given.map((g) => g.itemId));
      const computed = flag ? [...BADGES.map((b) => ['BADGE', b]), ...PAINTS.map((p) => ['PAINT', p])].filter(([, c]) => !held.has(c.id))
        .map(([kind, c]) => ({ kind, itemId: c.id, itemName: c.name, accountId: v.accountId, source: 'ALL_COSMETICS', reason: null, grantedBy: flag.by, grantedAt: flag.since,
          orderId: null, orderName: null, orderStatus: null, codeBatchId: null, codeBatchName: null, revokedAt: null, revokedBy: null, revokeReason: null, active: true })) : [];
      return { data: { entitlementGraph: [...given, ...computed, ...graphOf(v.accountId).filter((g) => g.kind === 'ROLE' || g.source !== 'STAFF')] } };
    case 'EntitlementHolders': {
      // Catalog items stand in for the made-up ones: odd ones held now by most, even ones taken back from some.
      // The catalogue's paints stand in for a monthly one too, so their holders graph fans out.
      const stand = { BADGE: ['BADGE1', 'BADGE2'], PAINT: ['PAINT1', 'PAINT2', 'PAINT3', 'MPNT110', 'MPNT100'] }[v.kind];
      const every = [ME_ID, ...OTHERS.map((o) => o.id)].flatMap((id, i) => graphOf(id).map((g) => ({ ...g, grantedAt: g.grantedAt ? new Date(Date.parse(g.grantedAt) - i * 5 * 3600_000).toISOString() : null })));
      const like = stand && !stand.includes(v.id) && !every.some((g) => g.itemId === v.id) ? stand[[...v.id].reduce((n, c) => n + c.charCodeAt(0), 0) % stand.length] : v.id;
      const all = every.filter((g) => g.kind === v.kind && g.itemId === like).map((g) => ({ ...g, itemId: v.id }));
      return { data: { entitlementHolders: all } };
    }
    case 'AccountRestrictions': {
      const now = Date.now();
      const rows = (RESTRICTIONS[v.accountId] ?? []).map((r) => ({ ...r, active: r.active && (!r.endsAt || Date.parse(r.endsAt) > now) }));
      return { data: { accountRestrictions: rows } };
    }
    case 'Audit': {
      const since = v.since ? Date.parse(v.since) : null;
      const until = v.until ? Date.parse(v.until) : null;
      if ((v.since && Number.isNaN(since)) || (v.until && Number.isNaN(until))) return err('since must be a time like 2026-11-17T00:00:00Z.', 'bad_time');
      let rows = AUDIT.filter((a) => (!v.targetKind || a.targetKind === v.targetKind) && (!v.targetId || a.targetId === v.targetId)
        && (!v.actorId || a.actorId === v.actorId) && (!v.action || a.action === v.action) && (!v.actions?.length || v.actions.includes(a.action))
        && (since === null || Date.parse(a.createdAt) >= since) && (until === null || Date.parse(a.createdAt) < until));
      if (v.before) rows = rows.filter((a) => a.id < v.before);
      return { data: { auditLog: rows.slice(0, v.limit ?? 50) } };
    }
    default:
      return null;
  }
}
