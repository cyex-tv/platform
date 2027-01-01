// Mock API: shop. See ../mock-api.mjs.
import { ME_ID, ME_SUMMARY, OTHERS, OWNERS, PAY_DELAY, PAY_WAITS, PAY_PAGE, PAYMENT_PROVIDER } from './config.mjs';
import { SUBSCRIPTION_FIELDS, beginTrial, giveDays, headDays, pastDue, planNow, renewing, runs, subAnswer, takeDays, trialPending } from './subscription.mjs';
import { BADGES, C_GRANTS, C_OWNED, C_SELECTED, C_TIME, PAINTS, addSubscription, isSubscriber } from './cosmetics.mjs';
import { publicAccount } from './directory.mjs';
import { err } from './sets.mjs';
import { eventExists } from './admin-events.mjs';
import { hasLogin } from './logins.mjs';

// ---- Shop and redeem codes (ADR 0016) ---------------------------------------------------
// SAMPLE DATA ONLY: four made-up shop items (bundles of the sample badges and paints above, one of
// them hidden), three sample orders and two sample code batches. The fake checkout COMPLETES
// IMMEDIATELY: startCheckout makes the order PAID at once and grants the cosmetics, with no payment
// page (checkoutUrl is null). The known sample code is SAMPLE-CODE-0001 (also
// "sample code 0001"; codes are compared normalized) and the disabled one OLD-CODE-0001. POLAR-TRIAL is a free-trial code (ADR 0055, the name is
// old): 14 days through a Stripe checkout, held for 2 hours and never past the code's end (ADR 0110). TRIAL-SOON ends
// 45 minutes after the mock starts, so its hold is that short; TRIAL-BUSY has one use, held by someone else (code_held).
// The checkout address is made up and opens nothing: finish it with `mutation { mockFinishCheckout }` on /v1/gql, signed
// in; the subscription mock then confirms it after MOCK_PAY_DELAY, as the webhook would. GIVEN-30 gives 30 days at once (skipCheckout). Operations
// are recognised by their root field; arguments are read from variables named like the arguments
// ($id, $input, $all, $itemId, $recipient, $code, $reason, $status, $accountId, $page, $perPage).
const shopId = (prefix, n) => prefix + String(n).padStart(26 - prefix.length, '0');
const S_FUTURE = '2027-06-01T00:00:00.000Z';
const mkItem = (n, rest) => ({ id: shopId('01JD8XSHP', n), description: 'Sample item (mock data)', currency: 'EUR', activeFrom: null,
  activeTo: null, stockLimit: null, subscriptionDays: null, visible: true, sortOrder: n, deleted: false, createdAt: C_TIME, updatedAt: C_TIME, ...rest });
export const SHOP_ITEMS = [
  mkItem(1, { name: 'Sample: Sunset pack', priceCents: 499, polarProductId: '3f2b8e1c-5a47-4d0e-9c1b-7a6d2e4f8b01', badgeIds: [BADGES[0].id, BADGES[3].id], paintIds: [PAINTS[0].id] }),
  mkItem(2, { name: 'Sample: Aurora', priceCents: 299, polarProductId: '3f2b8e1c-5a47-4d0e-9c1b-7a6d2e4f8b02', badgeIds: [BADGES[2].id], paintIds: [PAINTS[1].id] }),
  mkItem(3, { name: 'Sample: Ember collector', priceCents: 799, polarProductId: '3f2b8e1c-5a47-4d0e-9c1b-7a6d2e4f8b03', stockLimit: 50, badgeIds: [BADGES[1].id], paintIds: [PAINTS[2].id] }),
  mkItem(4, { name: 'Sample: Coming soon', priceCents: 999, polarProductId: '3f2b8e1c-5a47-4d0e-9c1b-7a6d2e4f8b04', visible: false, activeFrom: S_FUTURE, badgeIds: [BADGES[0].id], paintIds: [PAINTS[2].id] }),
  // More to buy, for the cart: all EUR, none owned by the signed-in account.
  mkItem(5, { name: 'Sample: Dusk', priceCents: 349, polarProductId: '3f2b8e1c-5a47-4d0e-9c1b-7a6d2e4f8b05', badgeIds: [], paintIds: [PAINTS[5].id] }),
  mkItem(6, { name: 'Sample: Mint', priceCents: 349, polarProductId: '3f2b8e1c-5a47-4d0e-9c1b-7a6d2e4f8b06', badgeIds: [], paintIds: [PAINTS[6].id] }),
  mkItem(7, { name: 'Sample: Rose', priceCents: 449, polarProductId: '3f2b8e1c-5a47-4d0e-9c1b-7a6d2e4f8b07', badgeIds: [], paintIds: [PAINTS[7].id] }),
  mkItem(8, { name: 'Sample: Mosaic, old', priceCents: 199, polarProductId: '3f2b8e1c-5a47-4d0e-9c1b-7a6d2e4f8b08', badgeIds: [], paintIds: [PAINTS[4].id], stockLimit: 3 }),
  // With days of subscription (ADR 0117): cosmetics and a month, and a paint with a week.
  mkItem(9, { name: 'Sample: Subscriber bundle', priceCents: 699, polarProductId: null, badgeIds: [BADGES[3].id], paintIds: [PAINTS[5].id, PAINTS[7].id], subscriptionDays: 30 }),
  mkItem(10, { name: 'Sample: Mint and a week', priceCents: 449, polarProductId: null, badgeIds: [], paintIds: [PAINTS[6].id], subscriptionDays: 7 }),
];
let orderSeq = 0;
const mkOrder = (buyerId, recipientId, item, status, at, rest = {}) => ({
  id: shopId('01JD8XORD', ++orderSeq), buyerId, recipientId, gift: buyerId !== recipientId, itemId: item.id, itemName: item.name, status,
  amountCents: item.priceCents, currency: item.currency, paidTotalCents: status === 'FAILED' ? null : item.priceCents,
  paidCurrency: status === 'FAILED' ? null : item.currency, provider: PAYMENT_PROVIDER, providerTransactionId: `${PAYMENT_PROVIDER === 'polar' ? 'checkout' : 'txn'}_mock_${orderSeq}`,
  cart: false, soldOut: false, lines: [], refundReason: null, createdAt: at, paidAt: status === 'FAILED' ? null : at, refundedAt: null, failedAt: null, refundRejectedAt: null, ...rest });
export const ORDERS = [
  mkOrder(ME_ID, ME_ID, SHOP_ITEMS[0], 'PAID', '2026-11-14T10:00:00.000Z'),
  mkOrder(ME_ID, ME_ID, SHOP_ITEMS[1], 'REFUNDED', '2026-11-12T09:00:00.000Z', { refundReason: 'Sample refund (mock data)', refundedAt: '2026-11-13T09:00:00.000Z' }),
  mkOrder(OTHERS[0].id, ME_ID, SHOP_ITEMS[2], 'PAID', '2026-11-15T18:00:00.000Z'),
  mkOrder(ME_ID, OTHERS[1].id, SHOP_ITEMS[1], 'PAID', '2026-11-13T12:00:00.000Z'), // a gift I sent
  // The provider rejected this refund after the cosmetics were taken back (the staff flag).
  mkOrder(OTHERS[1].id, OTHERS[1].id, SHOP_ITEMS[0], 'REFUNDED', '2026-11-10T09:00:00.000Z', { refundReason: 'Sample refund (mock data)', refundedAt: '2026-11-11T09:00:00.000Z', refundRejectedAt: '2026-11-11T09:05:00.000Z' }),
  // A refund already running: the first try answers refund_in_progress, the second goes through.
  mkOrder(OTHERS[2].id, OTHERS[2].id, SHOP_ITEMS[1], 'PAID', '2026-11-16T09:00:00.000Z', { refundBusy: true }),
];
// A cart order: the buyer paid for several items at once, each for themselves or as a gift (ADR 0074).
// `entries` are items (for the buyer) or { item, to } (a gift for account `to`). `cart`, the summary
// name and one line each, with its recipient.
const mkCartOrder = (buyerId, entries, status, at, rest = {}) => {
  const lined = entries.map((e) => (e.item ? e : { item: e, to: buyerId }));
  const items = lined.map((e) => e.item);
  const first = items[0];
  const o = mkOrder(buyerId, buyerId, first, status, at, rest);
  const lineStatus = status === 'PAID' ? 'GRANTED' : status === 'REFUNDED' ? 'REFUNDED' : 'PENDING';
  return Object.assign(o, {
    cart: true, itemName: items.length > 1 ? `${first.name} + ${items.length - 1} more` : first.name,
    amountCents: items.reduce((n, i) => n + i.priceCents, 0), paidTotalCents: status === 'FAILED' ? null : items.reduce((n, i) => n + i.priceCents, 0),
    lines: lined.map(({ item: i, to }, n) => ({ id: `${o.id}L${n + 1}`, itemId: i.id, itemName: i.name, amountCents: i.priceCents, status: lineStatus,
      unfulfilledReason: null, refundReason: status === 'REFUNDED' ? o.refundReason : null, refundedAt: status === 'REFUNDED' ? o.refundedAt : null,
      recipientId: to, gift: to !== buyerId })),
  });
};
ORDERS.push(mkCartOrder(ME_ID, [SHOP_ITEMS[0], SHOP_ITEMS[1], SHOP_ITEMS[2]], 'PAID', '2026-11-17T08:30:00.000Z'));
// Another buyer's cart with gifts: one for me (I see only my line), one for someone else.
ORDERS.push(mkCartOrder(OTHERS[2].id, [SHOP_ITEMS[4], { item: SHOP_ITEMS[1], to: ME_ID }, { item: SHOP_ITEMS[1], to: OTHERS[3].id }], 'PAID', '2026-11-18T08:30:00.000Z'));
// Paid after the last copy had gone: nothing given, and the money goes back. One item whose refund is being
// sent, one whose refund Polar refused (staff do it), and a cart with one line of three.
const SOLD_OUT = 'Sold out before the payment arrived';
ORDERS.push(mkOrder(ME_ID, ME_ID, SHOP_ITEMS[7], 'PAID', '2026-11-16T20:00:00.000Z', { soldOut: true, refundReason: SOLD_OUT }));
ORDERS.push(mkOrder(OTHERS[3].id, OTHERS[3].id, SHOP_ITEMS[7], 'PAID', '2026-11-16T20:05:00.000Z', { soldOut: true }));
ORDERS.push(mkCartOrder(ME_ID, [SHOP_ITEMS[5], SHOP_ITEMS[7], { item: SHOP_ITEMS[6], to: OTHERS[1].id }], 'PAID', '2026-11-16T20:10:00.000Z'));
Object.assign(ORDERS.at(-1).lines[1], { status: 'UNFULFILLED', unfulfilledReason: 'sold_out', refundReason: SOLD_OUT });
// Accounts that can't receive gifts (as a blocked account can't): for the cart's "can't receive" flag.
const NO_GIFTS = new Set([OWNERS[10].id]);
const normCode = (c) => String(c ?? '').toUpperCase().replace(/[\s-]/g, '').replace(/O/g, '0').replace(/[IL]/g, '1');
let codeSeq = 0;
// One code of a batch: its normalized text (the mock keeps it; the API keeps only a hash), what staff see of it, and whether it is off.
// `sealed`: kept as made, as the API keeps generated codes since ADR 0059 (with a server key), so codes.reveal can show it.
// A generated code's hint shows at most min(4, random - 6) of its last characters (ADR 0059), so 6 random ones stay hidden.
const codeRow = (shown, custom = false, sealed = false, prefix = '') => {
  const alnum = shown.replace(/[^A-Z0-9]/gi, '').toUpperCase();
  const n = Math.min(4, Math.max(0, alnum.length - prefix.length - 6));
  const hint = custom ? shown : n ? `\u2026${alnum.slice(-n)}` : `${prefix}\u2026`;
  return { id: shopId('01JD8XCOD', ++codeSeq), code: normCode(shown), hint, sealed: sealed && !custom ? shown : null, disabledAt: null, createdAt: C_TIME };
};
const mkBatch = (n, rest) => ({ id: shopId('01JD8XCBT', n), itemId: null, expiresAt: null, disabledAt: null, createdBy: ME_SUMMARY, createdAt: C_TIME,
  custom: false, codeLength: 16, maxUses: null, perAccountLimit: null, startsAt: null, note: '', subscriptionDays: null, skipCheckout: false, autoRenew: true,
  eventIds: [], ...rest });
const CODE_BATCHES = [
  mkBatch(1, { name: 'Sample giveaway', prefix: 'SAMPLE', usesPerCode: 100, badgeIds: [BADGES[1].id], paintIds: [PAINTS[2].id], codes: [codeRow('SAMPLE-CODE-0001')],
    note: 'Sample batch (mock data)' }),
  mkBatch(2, { name: 'Sample: old stream', prefix: 'OLD', usesPerCode: 1, badgeIds: [BADGES[0].id], paintIds: [], disabledAt: '2026-11-10T12:00:00.000Z', codes: [codeRow('OLD-CODE-0001')] }),
  mkBatch(4, { name: 'Sample: free trial', prefix: '', custom: true, usesPerCode: 500, maxUses: 500, perAccountLimit: 1, badgeIds: [BADGES[3].id], paintIds: [],
    subscriptionDays: 14, codes: [codeRow('POLAR-TRIAL', true)], note: 'Free trial, 14 days (mock data)' }),
  mkBatch(5, { name: 'Sample: given days', prefix: '', custom: true, usesPerCode: 500, maxUses: 500, perAccountLimit: 1, badgeIds: [], paintIds: [],
    subscriptionDays: 30, skipCheckout: true, codes: [codeRow('GIVEN-30', true)], note: 'No checkout, 30 days at once (mock data)' }),
  // Made after ADR 0059: one string of 10 characters, kept sealed, so codes.reveal shows them. NEWCODE234 redeems (7 days at once).
  mkBatch(6, { name: 'Sample: new format', prefix: '', codeLength: 10, usesPerCode: 1, badgeIds: [BADGES[2].id], paintIds: [], subscriptionDays: 7, skipCheckout: true,
    codes: ['NEWCODE234', 'K7PX2QMWRT', 'H4ZB9CVNEY'].map((c) => codeRow(c, false, true)), note: 'Revealable codes (mock data)' }),
];
// The hold samples go first, so the list (newest first) keeps the older batches on its first page.
const HOLD_BATCHES = [
  mkBatch(7, { name: 'Sample: trial ending soon', prefix: '', custom: true, usesPerCode: 500, maxUses: 500, perAccountLimit: 1, badgeIds: [], paintIds: [],
    expiresAt: new Date(Date.now() + 45 * 60_000).toISOString(), subscriptionDays: 14, codes: [codeRow('TRIAL-SOON', true)], autoRenew: false, note: 'Ends within the hour, doesn’t renew (mock data)' }),
  mkBatch(8, { name: 'Sample: single trial', prefix: '', custom: true, usesPerCode: 1, maxUses: 1, badgeIds: [], paintIds: [],
    subscriptionDays: 14, codes: [codeRow('TRIAL-BUSY', true)], note: 'One use, held by someone else (mock data)' }),
];
CODE_BATCHES.unshift(...HOLD_BATCHES);
/** How long a code is held for its checkout (ADR 0110). */
const HOLD_MS = 120 * 60_000;
let checkoutSeq = 0;
const SAMPLE_BATCH = CODE_BATCHES.find((b) => b.prefix === 'SAMPLE');
const REDEMPTIONS = [ // { batchId, codeId, code, accountId, status, redeemedAt, completedAt, heldUntil }
  { batchId: SAMPLE_BATCH.id, codeId: SAMPLE_BATCH.codes[0].id, code: SAMPLE_BATCH.codes[0].code, accountId: OTHERS[0].id, status: 'DONE', redeemedAt: '2026-11-20T18:00:00.000Z', completedAt: '2026-11-20T18:00:00.000Z', heldUntil: null },
  { batchId: SAMPLE_BATCH.id, codeId: SAMPLE_BATCH.codes[0].id, code: SAMPLE_BATCH.codes[0].code, accountId: OTHERS[1].id, status: 'DONE', redeemedAt: '2026-11-21T19:30:00.000Z', completedAt: '2026-11-21T19:30:00.000Z', heldUntil: null },
];
{
  const busy = HOLD_BATCHES[1];
  REDEMPTIONS.push({ batchId: busy.id, codeId: busy.codes[0].id, code: busy.codes[0].code, accountId: OTHERS[2].id, status: 'PENDING', redeemedAt: new Date().toISOString(), completedAt: null,
    heldUntil: new Date(Date.now() + HOLD_MS).toISOString(), checkoutId: 'checkout_mock_trial_other' });
}
/** A hold that ran out counts for nothing: neither the account nor the code used it. */
const dropLapsed = () => {
  for (let i = REDEMPTIONS.length - 1; i >= 0; i--) {
    const r = REDEMPTIONS[i];
    if (r.status === 'PENDING' && !r.paying && Date.parse(r.heldUntil) <= Date.now()) REDEMPTIONS.splice(i, 1);
  }
};
const CODE_FAILS = []; // times of wrong codes (the mock has one signed-in account)
const IDEMPOTENT = new Map(); // `${account}:${op}:${key}` → { request, answer } (kept until restart)
// The generator's readable alphabet (no 0, 1, I, L or O), as the API's.
const CODE_ALPHABET = 'ABCDEFGHJKMNPQRSTUVWXYZ23456789';

const itemOf = (id) => SHOP_ITEMS.find((i) => i.id === id);
const itemsOfOrder = (o) => (o.cart ? o.lines.map((l) => itemOf(l.itemId)) : [itemOf(o.itemId)]).filter(Boolean);
// Who gets each thing an order sells: [recipient, item] per line (a cart), or the order's recipient; not what had sold out.
const givenBy = (o) => (o.cart ? o.lines.filter((l) => !l.unfulfilledReason).map((l) => [l.recipientId ?? o.recipientId, itemOf(l.itemId)]) : o.soldOut ? [] : [[o.recipientId, itemOf(o.itemId)]]).filter(([, i]) => i);
const stockLeftOf = (item) => (item.stockLimit == null ? null
  : Math.max(0, item.stockLimit - ORDERS.filter((o) => o.status === 'PAID' && !o.soldOut).reduce((n, o) => n + (o.cart ? o.lines.filter((l) => l.itemId === item.id && l.status !== 'REFUNDED' && !l.unfulfilledReason).length : o.itemId === item.id ? 1 : 0), 0)));
const ownsAll = (accountId, badgeIds, paintIds) => {
  const o = C_OWNED[accountId] ?? { BADGE: [], PAINT: [] };
  return badgeIds.length + paintIds.length > 0 && badgeIds.every((id) => o.BADGE.includes(id)) && paintIds.every((id) => o.PAINT.includes(id));
};
const isAvailable = (item) => {
  const now = Date.now();
  return item.visible && !item.deleted && (!item.activeFrom || Date.parse(item.activeFrom) <= now) && (!item.activeTo || Date.parse(item.activeTo) > now)
    && stockLeftOf(item) !== 0 && item.badgeIds.length + item.paintIds.length > 0;
};
// The layout staff saved (ADR 0119); null until then. Visitors get only what is on sale.
let layout = null;
const layoutOut = (all) => layout && { ...layout, rows: layout.rows.flatMap((r) => {
  const blocks = r.blocks.map((b) => ({ ...b, itemIds: b.itemIds.filter((id) => { const i = itemOf(id); return i && !i.deleted && (all || i.visible); }) })).filter((b) => b.itemIds.length);
  return blocks.length ? [{ ...r, blocks }] : [];
}) };
const shopItemOut = (item, session) => ({
  ...item, badges: BADGES.filter((b) => item.badgeIds.includes(b.id)), paints: PAINTS.filter((p) => item.paintIds.includes(p.id)),
  stockLeft: stockLeftOf(item), available: isAvailable(item), owned: Boolean(session) && ownsAll(ME_ID, item.badgeIds, item.paintIds),
});
const summaryOf = (id) => (id ? publicAccount(id) ?? { id, displayName: '', avatar: null } : null);
const lineOut = (o, l) => ({ ...l, recipient: summaryOf(l.recipientId ?? o.recipientId), gift: Boolean(l.gift) });
const orderOut = (o) => ({ ...o, buyer: summaryOf(o.buyerId), recipient: summaryOf(o.recipientId), lines: o.lines.map((l) => lineOut(o, l)) });
// As the API: a gift's recipient sees it once paid, without what the buyer paid or the transaction;
// a gift line's recipient sees the cart as a gift to them, with only their lines.
const shownToRecipient = (o) => o.status === 'PAID' || o.status === 'REFUNDED';
const giftedTo = (o, id) => o.cart && o.lines.some((l) => l.gift && l.recipientId === id);
const partyOf = (o) => o.buyerId === ME_ID || ((o.recipientId === ME_ID || giftedTo(o, ME_ID)) && shownToRecipient(o));
// The buyer and a recipient never see staff's reasons (a refund's, or why a line couldn't be given).
const hideReasons = (o) => ({ ...o, lines: o.lines.map((l) => ({ ...l, unfulfilledReason: null, refundReason: null })) });
const partyOut = (o) => {
  if (o.buyerId === ME_ID) return hideReasons(orderOut(o));
  const out = { ...orderOut(o), amountCents: 0, paidTotalCents: null, paidCurrency: null, providerTransactionId: null };
  if (o.cart) {
    const mine = out.lines.filter((l) => l.gift && l.recipient?.id === ME_ID).map((l) => ({ ...l, amountCents: 0 }));
    Object.assign(out, { lines: mine, gift: true, recipient: ME_SUMMARY, itemId: mine[0]?.itemId ?? out.itemId,
      itemName: mine.length > 1 ? `${mine[0].itemName} + ${mine.length - 1} more` : mine[0]?.itemName ?? out.itemName });
  }
  return hideReasons(out);
};
const batchCosmetics = (b) => {
  const item = b.itemId ? itemOf(b.itemId) : null;
  return { badgeIds: [...new Set([...(item?.badgeIds ?? []), ...b.badgeIds])], paintIds: [...new Set([...(item?.paintIds ?? []), ...b.paintIds])] };
};
const usedOf = (b) => REDEMPTIONS.filter((r) => r.batchId === b.id && r.status === 'DONE').length;
const batchStatus = (b, now = Date.now()) => {
  if (b.disabledAt) return 'DISABLED';
  if (b.expiresAt && Date.parse(b.expiresAt) <= now) return 'EXPIRED';
  if (b.startsAt && Date.parse(b.startsAt) > now) return 'SCHEDULED';
  const used = usedOf(b);
  if ((b.maxUses != null && used >= b.maxUses) || used >= b.usesPerCode * b.codes.length) return 'USED_UP';
  return 'ACTIVE';
};
const batchOut = (b) => ({ id: b.id, name: b.name, prefix: b.prefix, itemId: b.itemId, itemName: b.itemId ? itemOf(b.itemId)?.name ?? null : null,
  badgeIds: b.badgeIds, paintIds: b.paintIds, eventIds: b.eventIds ?? [], codeCount: b.codes.length, usesPerCode: b.usesPerCode,
  redemptions: usedOf(b), expiresAt: b.expiresAt, disabledAt: b.disabledAt, createdBy: b.createdBy, createdAt: b.createdAt,
  custom: b.custom, customCode: b.custom ? b.codes[0]?.hint ?? null : null, codeLength: b.codeLength, maxUses: b.maxUses, perAccountLimit: b.perAccountLimit,
  startsAt: b.startsAt, note: b.note, subscriptionDays: b.subscriptionDays, skipCheckout: b.skipCheckout, autoRenew: b.autoRenew,
  pending: REDEMPTIONS.filter((r) => r.batchId === b.id && r.status === 'PENDING').length, disabledCodes: b.codes.filter((c) => c.disabledAt).length,
  status: batchStatus(b) });
const codeOut = (b, c) => ({ id: c.id, hint: c.hint, uses: REDEMPTIONS.filter((r) => r.codeId === c.id && r.status === 'DONE').length,
  pending: REDEMPTIONS.filter((r) => r.codeId === c.id && r.status === 'PENDING').length, disabledAt: c.disabledAt, createdAt: c.createdAt ?? b.createdAt,
  revealable: Boolean(c.sealed) });
const redemptionOut = (r) => {
  const b = CODE_BATCHES.find((x) => x.id === r.batchId);
  const c = b?.codes.find((x) => x.id === r.codeId);
  return { codeId: r.codeId, codeHint: c?.hint ?? '', account: summaryOf(r.accountId), status: r.status, redeemedAt: r.redeemedAt, completedAt: r.completedAt, heldUntil: r.heldUntil };
};
// Gives the account what it does not own yet; returns the new cosmetics.
function grantAll(accountId, badgeIds, paintIds, source, reason) {
  const owned = (C_OWNED[accountId] ??= { BADGE: [], PAINT: [] });
  const fresh = { BADGE: badgeIds.filter((id) => !owned.BADGE.includes(id)), PAINT: paintIds.filter((id) => !owned.PAINT.includes(id)) };
  for (const kind of ['BADGE', 'PAINT']) for (const cosmeticId of fresh[kind]) {
    owned[kind].push(cosmeticId);
    C_GRANTS.unshift({ accountId, kind, cosmeticId, source, reason, grantedBy: ME_SUMMARY, grantedAt: new Date().toISOString() });
  }
  return { badges: BADGES.filter((b) => fresh.BADGE.includes(b.id)), paints: PAINTS.filter((p) => fresh.PAINT.includes(p.id)) };
}
// Gives the account an item: its cosmetics, and its days of subscription (the mock keeps time for the signed-in account only).
function giveItem(accountId, item, order) {
  grantAll(accountId, item.badgeIds, item.paintIds, 'PURCHASE', `Order ${order.id} (mock data)`);
  if (item.subscriptionDays && accountId === ME_ID) giveDays(item.subscriptionDays);
}
// Takes an item's cosmetics and days back from an account (a refund).
function revokeItem(accountId, item) {
  if (item?.subscriptionDays && accountId === ME_ID) takeDays(item.subscriptionDays);
  const owned = C_OWNED[accountId];
  for (const [kind, key, ids] of [['BADGE', 'badgeId', item?.badgeIds ?? []], ['PAINT', 'paintId', item?.paintIds ?? []]]) {
    if (!owned) break;
    owned[kind] = owned[kind].filter((id) => !ids.includes(id));
    const sel = C_SELECTED[accountId];
    if (sel && ids.includes(sel[key])) sel[key] = null;
    for (let i = C_GRANTS.length - 1; i >= 0; i--) {
      const g = C_GRANTS[i];
      if (g.accountId === accountId && g.kind === kind && ids.includes(g.cosmeticId)) C_GRANTS.splice(i, 1);
    }
  }
}
function checkShopItem(input) {
  const name = input?.name;
  if (typeof name !== 'string' || !name.trim() || name.trim().length > 64) return ['Names are 1 to 64 characters.', 'bad_name'];
  const badgeIds = input.badgeIds ?? [];
  const paintIds = input.paintIds ?? [];
  if (badgeIds.length + paintIds.length < 1 || badgeIds.length + paintIds.length > 10 || !badgeIds.every((id) => BADGES.some((b) => b.id === id))
    || !paintIds.every((id) => PAINTS.some((p) => p.id === id))) return ['Pick 1 to 10 existing badges and paints.', 'bad_cosmetics'];
  const polar = input.polarProductId ?? '';
  if (polar && !/^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/.test(polar)) return ['Use a Polar product ID: a lowercase UUID.', 'bad_polar_product_id'];
  if (input.subscriptionDays != null && !(Number.isInteger(input.subscriptionDays) && input.subscriptionDays >= 1 && input.subscriptionDays <= 3650)) return ['Subscription days must be 1 to 3.650, or empty for none.', 'bad_days'];
  if (!Number.isInteger(input.priceCents) || input.priceCents < 0 || input.priceCents > 100000) return ['The price is 0 to 100000 cents.', 'bad_price'];
  return null;
}
const shopItemFrom = (id, input, before) => ({
  ...(before ?? { sortOrder: 0, deleted: false, createdAt: new Date().toISOString() }), id, name: input.name.trim(), description: input.description ?? '',
  priceCents: input.priceCents, currency: input.currency ?? 'EUR', polarProductId: input.polarProductId || null, badgeIds: input.badgeIds ?? [], paintIds: input.paintIds ?? [],
  activeFrom: input.activeFrom ?? null, activeTo: input.activeTo ?? null, stockLimit: input.stockLimit ?? null, subscriptionDays: input.subscriptionDays ?? null, visible: input.visible ?? true,
  sortOrder: input.sortOrder ?? before?.sortOrder ?? SHOP_ITEMS.length, updatedAt: new Date().toISOString(),
});
// The renewing subscription, its plans and gifts live in ./subscription.mjs.

// Pause and the shop banner (ADR 0076): one row, as the real shop_settings. Paused refuses new
// checkouts (shop_paused); the banner shows while on and inside its times. Its version goes up
// when the text, link or tone change, so a closed banner shows again.
const SHOP_SETTINGS = { paused: false, pausedAt: null, banner: null, version: 0, updatedAt: null, updatedBy: null };
const bannerLive = (b, now = Date.now()) => Boolean(b && b.enabled && (!b.startsAt || Date.parse(b.startsAt) <= now) && (!b.endsAt || now < Date.parse(b.endsAt)));
const bannerOut = () => (SHOP_SETTINGS.banner ? { ...SHOP_SETTINGS.banner, version: SHOP_SETTINGS.version } : null);
const shopStatusOut = () => ({ paused: SHOP_SETTINGS.paused, banner: bannerLive(SHOP_SETTINGS.banner) ? bannerOut() : null, provider: 'polar' });
const shopSettingsOut = () => ({ paused: SHOP_SETTINGS.paused, pausedAt: SHOP_SETTINGS.pausedAt, banner: bannerOut(), bannerLive: bannerLive(SHOP_SETTINGS.banner),
  updatedAt: SHOP_SETTINGS.updatedAt, updatedBy: SHOP_SETTINGS.updatedBy });
const SAFE_LINK = /^(https:\/\/[^\s]+|\/[^\s/][^\s]*|\/)$/;
function setShopBanner(input) {
  if (!input) { SHOP_SETTINGS.banner = null; return null; }
  const text = String(input.text ?? '').trim();
  if (!text || [...text].length > 200 || /[\r\n]/.test(text)) return ['Banners are one line of 1 to 200 characters.', 'bad_text'];
  const linkUrl = (input.linkUrl ?? '').trim() || null;
  if (linkUrl && !SAFE_LINK.test(linkUrl)) return ['Use an https:// link or a cyex.tv path like /shop.', 'bad_link'];
  const now = Date.now();
  if (input.endsAt && (Date.parse(input.endsAt) <= now || (input.startsAt && Date.parse(input.endsAt) <= Date.parse(input.startsAt)))) return ['The end must be in the future and after the start.', 'bad_time'];
  const tone = input.tone ?? 'INFO';
  const before = SHOP_SETTINGS.banner;
  if (!before || before.text !== text || before.linkUrl !== linkUrl || before.tone !== tone) SHOP_SETTINGS.version += 1;
  SHOP_SETTINGS.banner = { text, linkUrl, tone, enabled: input.enabled ?? true, startsAt: input.startsAt ?? null, endsAt: input.endsAt ?? null };
  return null;
}
const pausedErr = () => err('The shop is paused for now, so nothing can be bought. Subscriptions aren’t affected.', 'shop_paused');

const pageOf = (rows, v, map) => {
  const per = Math.min(100, Math.max(1, v.perPage ?? 50));
  const page = Math.max(1, v.page ?? 1);
  return { total: rows.length, items: rows.slice((page - 1) * per, page * per).map(map) };
};

// The shop and redeem-code root fields. Returns null when the operation has none.
export function shopAnswer(q, v, session, admin) {
  const has = (field) => new RegExp(`\\b${field}\\s*[({]`).test(q) || new RegExp(`\\b${field}\\s*$`, 'm').test(q);
  const mutation = /^\s*mutation/.test(q);
  const staff = (perm) => (!session ? err('Sign in to use this.', 'signed_out') : admin ? null : err(`Requires ${perm}.`, 'forbidden'));
  const signedOut = () => (session ? null : err('Sign in to use this.', 'signed_out'));
  dropLapsed();
  if (SUBSCRIPTION_FIELDS.test(q)) {
    return subAnswer(q, v, session, has, signedOut);
  }
  if (!mutation) {
    if (has('shopStatus') && !has('shopSettings')) return { data: { shopStatus: shopStatusOut() } };
    if (has('shopSettings')) {
      const denied = staff('shop.manage');
      if (denied) return denied;
      return { data: { shopSettings: shopSettingsOut() } };
    }
    const fields = ['shopItems', 'shopLayout', 'shopItem', 'myOrders', 'order', 'cartGiftCheck', 'orders', 'codeBatches', 'codeBatch', 'redeemCodes', 'codeRedemptions'].filter(has);
    if (!fields.length) return null;
    const data = {};
    for (const f of fields) {
      if (f === 'shopItems') {
        if (v.all) {
          const denied = staff('shop.items_view');
          if (denied) return denied;
        }
        const rows = SHOP_ITEMS.filter((i) => (v.all ? true : i.visible && !i.deleted)).sort((a, b) => a.sortOrder - b.sortOrder);
        data.shopItems = rows.map((i) => shopItemOut(i, session));
      }
      if (f === 'shopLayout') {
        if (v.all) {
          const denied = staff('shop.items_view');
          if (denied) return denied;
        }
        data.shopLayout = layoutOut(v.all);
      }
      if (f === 'shopItem') {
        const item = itemOf(v.id);
        data.shopItem = item && (isAvailable(item) || (session && admin)) ? shopItemOut(item, session) : null;
      }
      if (f === 'myOrders') {
        const denied = signedOut();
        if (denied) return denied;
        const rows = ORDERS.filter(partyOf).sort((a, b) => b.createdAt.localeCompare(a.createdAt));
        data.myOrders = pageOf(rows, v, partyOut);
      }
      if (f === 'order') {
        const o = ORDERS.find((x) => x.id === v.id);
        if (o && o.status === 'PENDING' && PAY_WAITS && Date.now() - Date.parse(o.createdAt) > PAY_DELAY) {
          Object.assign(o, { status: 'PAID', paidAt: new Date().toISOString(), paidTotalCents: o.amountCents, paidCurrency: o.currency });
          for (const [to, it] of givenBy(o)) giveItem(to, it, o);
          for (const l of o.lines) l.status = 'GRANTED';
        }
        data.order = !o || !session ? null : admin ? orderOut(o) : partyOf(o) ? partyOut(o) : null;
      }
      if (f === 'cartGiftCheck') {
        const denied = signedOut();
        if (denied) return denied;
        const lines = Array.isArray(v.lines) ? v.lines : [];
        if (lines.length > 25) return err('A cart holds at most 25 items.', 'cart_too_large');
        data.cartGiftCheck = lines.filter((l) => l.recipientId).map((l) => {
          const who = l.recipientId === ME_ID || NO_GIFTS.has(l.recipientId) ? null : publicAccount(l.recipientId);
          const item = itemOf(l.itemId);
          return { itemId: l.itemId, recipientId: l.recipientId, recipient: who, canReceive: Boolean(who), owned: Boolean(who && item && ownsAll(who.id, item.badgeIds, item.paintIds)) };
        });
      }
      if (f === 'orders') {
        const denied = staff('shop.orders');
        if (denied) return denied;
        const rows = ORDERS.filter((o) => (!v.status || o.status === v.status) && (!v.itemId || o.itemId === v.itemId)
          && (!v.accountId || o.buyerId === v.accountId || o.recipientId === v.accountId || o.lines.some((l) => l.recipientId === v.accountId))).sort((a, b) => b.createdAt.localeCompare(a.createdAt));
        data.orders = pageOf(rows, v, orderOut);
      }
      if (f === 'codeBatches') {
        const denied = staff('codes.view');
        if (denied) return denied;
        data.codeBatches = pageOf([...CODE_BATCHES].reverse(), v, batchOut);
      }
      if (f === 'codeBatch' || f === 'redeemCodes' || f === 'codeRedemptions') {
        const denied = staff('codes.view');
        if (denied) return denied;
        const b = CODE_BATCHES.find((x) => x.id === (f === 'codeBatch' ? v.id : v.batchId));
        if (f === 'codeBatch') data.codeBatch = b ? batchOut(b) : null;
        if (f === 'redeemCodes') data.redeemCodes = pageOf(b?.codes ?? [], v, (c) => codeOut(b, c));
        if (f === 'codeRedemptions') {
          const rows = REDEMPTIONS.filter((r) => r.batchId === b?.id).sort((x, y) => (y.completedAt ?? y.redeemedAt).localeCompare(x.completedAt ?? x.redeemedAt));
          data.codeRedemptions = pageOf(rows, v, redemptionOut);
        }
      }
    }
    return { data };
  }
  for (const field of ['setShopPaused', 'setShopBanner']) {
    if (!has(field)) continue;
    const denied = staff('shop.manage');
    if (denied) return denied;
    if (field === 'setShopPaused') {
      if (Boolean(v.paused) !== SHOP_SETTINGS.paused) {
        SHOP_SETTINGS.paused = Boolean(v.paused);
        SHOP_SETTINGS.pausedAt = SHOP_SETTINGS.paused ? new Date().toISOString() : null;
        SHOP_SETTINGS.updatedAt = new Date().toISOString();
        SHOP_SETTINGS.updatedBy = ME_SUMMARY;
      }
    } else {
      const bad = setShopBanner(v.input ?? null);
      if (bad) return err(...bad);
      SHOP_SETTINGS.updatedAt = new Date().toISOString();
      SHOP_SETTINGS.updatedBy = ME_SUMMARY;
    }
    return { data: { [field]: shopSettingsOut() } };
  }
  for (const [field, perm] of [['createShopItem', 'shop.items_edit'], ['updateShopItem', 'shop.items_edit'], ['deleteShopItem', 'shop.items_delete'], ['arrangeShopItems', 'shop.items_arrange'], ['saveShopLayout', 'shop.items_arrange'],
    ['refundOrder', 'shop.refund'], ['refundOrderLine', 'shop.refund'], ['createCodeBatch', 'codes.create'], ['disableCodeBatch', 'codes.disable'], ['enableCodeBatch', 'codes.disable'],
    ['setRedeemCodeDisabled', 'codes.disable'], ['revealRedeemCodes', 'codes.reveal'], ['deleteCodeBatch', 'codes.delete']]) {
    if (!has(field)) continue;
    const denied = staff(perm);
    if (denied) return denied;
    const input = v.input ?? {};
    switch (field) {
      case 'createShopItem':
      case 'updateShopItem': {
        const before = field === 'updateShopItem' ? itemOf(v.id) : null;
        if (field === 'updateShopItem' && (!before || before.deleted)) return err('Not found.', 'not_found');
        const bad = checkShopItem(input);
        if (bad) return err(...bad);
        const item = shopItemFrom(before?.id ?? shopId('01JD8XSHP', 100 + SHOP_ITEMS.length), input, before);
        if (before) SHOP_ITEMS[SHOP_ITEMS.indexOf(before)] = item;
        else SHOP_ITEMS.push(item);
        return { data: { [field]: shopItemOut(item, session) } };
      }
      case 'arrangeShopItems': {
        const ids = Array.isArray(v.ids) ? v.ids : [];
        if (!ids.length || ids.length > 1000 || new Set(ids).size !== ids.length) return err('Send each item once, at most 1,000 of them, in the order they should have.', 'bad_order');
        const place = (i) => (ids.includes(i.id) ? ids.indexOf(i.id) : ids.length);
        const live = SHOP_ITEMS.filter((i) => !i.deleted).sort((a, b) => a.sortOrder - b.sortOrder).sort((a, b) => place(a) - place(b));
        live.forEach((i, n) => (i.sortOrder = n));
        return { data: { arrangeShopItems: live.map((i) => shopItemOut(i, session)) } };
      }
      case 'saveShopLayout': {
        if (input.version !== (layout?.version ?? 0)) return err('Someone else arranged the shop meanwhile. Load it again and redo your change.', 'layout_changed');
        const all = input.rows.flatMap((r) => r.blocks.flatMap((b) => b.itemIds));
        const fits = input.rows.length <= 50 && new Set(all).size === all.length && input.rows.every((r) => r.blocks.length >= 1 && r.blocks.length <= 4
          && r.blocks.reduce((n, b) => n + b.width, 0) === 100 && r.blocks.every((b) => b.width >= 20 && b.columns >= 1 && b.columns <= 4 && b.itemIds.length >= 1 && b.itemIds.length <= 12));
        if (!fits) return err('The layout has a row, width or group that isn’t allowed.', 'bad_layout');
        if (!input.order.length || new Set(input.order).size !== input.order.length) return err('Send each item once, at most 1,000 of them, in the order they should have.', 'bad_order');
        const place = (i) => (input.order.includes(i.id) ? input.order.indexOf(i.id) : input.order.length);
        SHOP_ITEMS.filter((i) => !i.deleted).sort((a, b) => a.sortOrder - b.sortOrder).sort((a, b) => place(a) - place(b)).forEach((i, n) => (i.sortOrder = n));
        layout = { version: input.version + 1, rest: input.rest, rows: input.rows };
        return { data: { saveShopLayout: layoutOut(true) } };
      }
      case 'deleteShopItem': {
        const item = itemOf(v.id);
        if (!item || item.deleted) return { data: { deleteShopItem: false } };
        item.deleted = true;
        item.updatedAt = new Date().toISOString();
        return { data: { deleteShopItem: true } };
      }
      case 'refundOrder': {
        const o = ORDERS.find((x) => x.id === v.id);
        if (!o) return err('Not found.', 'not_found');
        if (typeof v.reason !== 'string' || !v.reason.trim()) return err('Give a reason of 1 to 500 characters.', 'bad_reason');
        if (v.reason.trim().length > 500) return err('Give a reason of 1 to 500 characters.', 'bad_reason');
        if (o.status === 'REFUNDED') return err('That order was refunded already.', 'already_refunded');
        if (o.refundBusy) { o.refundBusy = false; return err('A refund for that order is already in progress.', 'refund_in_progress'); }
        if (o.status !== 'PAID') return err('Only paid orders can be refunded.', 'not_refundable');
        o.status = 'REFUNDED';
        o.refundReason = v.reason.trim();
        o.refundedAt = new Date().toISOString();
        // A cart order refunds every line not refunded yet.
        for (const l of o.lines) if (l.status !== 'REFUNDED') Object.assign(l, { status: 'REFUNDED', refundReason: o.refundReason, refundedAt: o.refundedAt });
        for (const [to, item] of givenBy(o)) revokeItem(to, item);
        return { data: { refundOrder: orderOut(o) } };
      }
      case 'refundOrderLine': {
        const o = ORDERS.find((x) => x.id === v.orderId);
        const line = o?.lines.find((l) => l.id === v.lineId);
        if (!o || !line) return err('Not found.', 'not_found');
        if (typeof v.reason !== 'string' || !v.reason.trim() || v.reason.trim().length > 500) return err('Give a reason of 1 to 500 characters.', 'bad_reason');
        if (line.status === 'REFUNDED') return err('That item was refunded already.', 'already_refunded');
        if (o.status !== 'PAID') return err('Only paid orders can be refunded.', 'not_refundable');
        const now = new Date().toISOString();
        Object.assign(line, { status: 'REFUNDED', refundReason: v.reason.trim(), refundedAt: now });
        // Only the line's recipient loses it (ADR 0074).
        revokeItem(line.recipientId ?? o.recipientId, itemOf(line.itemId));
        // The last line refunded makes the order refunded.
        if (o.lines.every((l) => l.status === 'REFUNDED')) Object.assign(o, { status: 'REFUNDED', refundReason: v.reason.trim(), refundedAt: now });
        return { data: { refundOrderLine: orderOut(o) } };
      }
      case 'createCodeBatch': {
        const custom = typeof input.code === 'string' && input.code.trim() ? input.code.trim().toUpperCase() : null;
        const prefix = custom ? '' : String(input.prefix ?? '').toUpperCase();
        // One string of 6 to 12 characters, a prefix included (ADR 0059); without a length: 10, or the prefix and 8 random, up to 12.
        const length = input.length ?? (prefix ? Math.min(12, prefix.length + 8) : 10);
        const now = Date.now();
        if (typeof input.name !== 'string' || !input.name.trim() || input.name.trim().length > 64) return err('Names are 1 to 64 characters.', 'bad_name');
        if (custom && !/^[A-Z0-9]{6,12}$/.test(custom)) return err('A custom code must be 6 to 12 letters or digits, without spaces or dashes.', 'bad_custom_code');
        if (!/^[A-Z0-9]{0,6}$/.test(prefix)) return err('Prefixes must be up to 6 letters or digits.', 'bad_prefix');
        if (!Number.isInteger(input.count) || input.count < 1 || input.count > 1000) return err('A batch has 1 to 1000 codes.', 'bad_count');
        if (custom && input.count !== 1) return err('A custom code is one code: make the count 1.', 'bad_custom_code');
        if (!Number.isInteger(length) || length < 6 || length > 12) return err('Codes have 6 to 12 characters.', 'bad_length');
        if (!custom && prefix.length + 6 > length) return err('The prefix must leave at least 6 random characters: make the code longer or the prefix shorter.', 'bad_prefix');
        const uses = input.usesPerCode ?? 1;
        if (!Number.isInteger(uses) || uses < 1 || uses > 1000000) return err('A code can be used 1 to 1.000.000 times.', 'bad_uses');
        if (input.maxUses != null && !(input.maxUses >= 1 && input.maxUses <= 1000000)) return err('Total uses must be 1 to 1.000.000, or empty for no total limit.', 'bad_max_uses');
        if (input.perAccountLimit != null && !(input.perAccountLimit >= 1 && input.perAccountLimit <= 1000)) return err('One account may redeem 1 to 1.000 codes of a batch, or leave it empty.', 'bad_account_limit');
        if (input.startsAt && Date.parse(input.startsAt) < now - 60_000) return err('The start is in the past. Pick a later time, or leave it empty to start now.', 'bad_window');
        if (input.expiresAt && Date.parse(input.expiresAt) <= now) return err('Expiration time must be in the future.', 'bad_time');
        if (input.startsAt && input.expiresAt && Date.parse(input.expiresAt) <= Date.parse(input.startsAt)) return err('The expiry must be after the start.', 'bad_window');
        if ((input.note ?? '').length > 500) return err('Notes are up to 500 characters.', 'bad_note');
        if (input.subscriptionDays != null && !(input.subscriptionDays >= 1 && input.subscriptionDays <= 3650)) return err('A code gives 1 to 3.650 days of subscription.', 'bad_days');
        if (input.skipCheckout && input.subscriptionDays == null) return err('Skipping the checkout needs days of subscription.', 'bad_skip_checkout');
        if (!input.skipCheckout && input.subscriptionDays > 730) return err('A free trial gives 1 to 730 days.', 'bad_days');
        const autoRenew = input.autoRenew ?? true;
        if (!autoRenew && (input.subscriptionDays == null || input.skipCheckout)) return err('Turning renewal off is only for trial codes.', 'bad_auto_renew');
        const badgeIds = input.badgeIds ?? [];
        const paintIds = input.paintIds ?? [];
        const eventIds = input.eventIds ?? [];
        if (!eventIds.every(eventExists)) return err('Pick existing events.', 'bad_events');
        if (input.itemId && !itemOf(input.itemId)) return err('Not found.', 'not_found');
        if ((!input.itemId && !badgeIds.length && !paintIds.length && !eventIds.length && input.subscriptionDays == null) || !badgeIds.every((id) => BADGES.some((b) => b.id === id))
          || !paintIds.every((id) => PAINTS.some((p) => p.id === id))) return err('Pick an item or 1 or more existing badges and paints.', 'bad_cosmetics');
        const taken = new Set(CODE_BATCHES.flatMap((b) => b.codes.map((c) => c.code)));
        if (custom && taken.has(normCode(custom))) return err('That code exists already. Pick another.', 'code_taken');
        const body = () => Array.from({ length: length - prefix.length }, () => CODE_ALPHABET[Math.floor(Math.random() * CODE_ALPHABET.length)]).join('');
        const shown = custom ? [custom] : [];
        while (shown.length < input.count) {
          const code = `${prefix}${body()}`;
          if (!taken.has(normCode(code))) { taken.add(normCode(code)); shown.push(code); }
        }
        const batch = mkBatch(100 + CODE_BATCHES.length, { name: input.name.trim(), prefix, usesPerCode: uses, itemId: input.itemId ?? null,
          expiresAt: input.expiresAt ?? null, badgeIds, paintIds, eventIds, codes: shown.map((c) => codeRow(c, Boolean(custom), true, custom ? '' : prefix)), createdAt: new Date().toISOString(),
          custom: Boolean(custom), codeLength: length, maxUses: input.maxUses ?? null, perAccountLimit: input.perAccountLimit ?? null, startsAt: input.startsAt ?? null,
          note: (input.note ?? '').trim(), subscriptionDays: input.subscriptionDays ?? null, skipCheckout: Boolean(input.skipCheckout), autoRenew });
        CODE_BATCHES.push(batch);
        return { data: { createCodeBatch: { batch: batchOut(batch), codes: shown, revealable: !custom } } };
      }
      case 'disableCodeBatch':
      case 'enableCodeBatch': {
        const b = CODE_BATCHES.find((x) => x.id === v.id);
        if (!b) return err('Not found.', 'not_found');
        if (field === 'disableCodeBatch') b.disabledAt ??= new Date().toISOString();
        else b.disabledAt = null;
        return { data: { [field]: batchOut(b) } };
      }
      case 'deleteCodeBatch': {
        const at = CODE_BATCHES.findIndex((x) => x.id === v.id);
        if (at < 0) return err('Not found.', 'not_found');
        if (!CODE_BATCHES[at].disabledAt) return err('Disable these codes first, then delete them.', 'codes_active');
        CODE_BATCHES.splice(at, 1);
        return { data: { deleteCodeBatch: true } };
      }
      case 'revealRedeemCodes': {
        const b = CODE_BATCHES.find((x) => x.id === v.batchId);
        if (!b) return err('Not found.', 'not_found');
        return { data: { revealRedeemCodes: pageOf(b.codes, v, (c) => ({ id: c.id, hint: c.hint, code: c.sealed })) } };
      }
      case 'setRedeemCodeDisabled': {
        const b = CODE_BATCHES.find((x) => x.codes.some((c) => c.id === v.id));
        const c = b?.codes.find((x) => x.id === v.id);
        if (!c) return err('Not found.', 'not_found');
        c.disabledAt = v.disabled ? c.disabledAt ?? new Date().toISOString() : null;
        return { data: { setRedeemCodeDisabled: codeOut(b, c) } };
      }
    }
  }
  // idempotencyKey, as the real API: a repeat with the same key answers the first result; the same
  // key with another request is refused; a failed request gives its key back.
  const keyed = (op, request, run) => {
    if (!v.idempotencyKey) return run();
    const at = `${ME_ID}:${op}:${v.idempotencyKey}`;
    const seen = IDEMPOTENT.get(at);
    const same = JSON.stringify(request);
    if (seen) return seen.request === same ? seen.answer : err('That idempotency key was used for a different request. Make a new one for each action.', 'idempotency_key_reused');
    const answer = run();
    if (!answer?.errors) IDEMPOTENT.set(at, { request: same, answer });
    return answer;
  };
  if (has('startCheckout')) {
    const denied = signedOut();
    if (denied) return denied;
    if (SHOP_SETTINGS.paused) return pausedErr();
    return keyed('startCheckout', [v.itemId, v.recipient ?? null], () => startCheckout(v));
  }
  if (has('startCartCheckout')) {
    const denied = signedOut();
    if (denied) return denied;
    if (SHOP_SETTINGS.paused) return pausedErr();
    const lines = cartLinesOf(v);
    return keyed('startCartCheckout', [lines.map((l) => `${l.itemId}:${l.recipientId ?? ''}`).sort()], () => startCartCheckout(lines));
  }
  if (has('redeemCode')) {
    const denied = signedOut();
    if (denied) return denied;
    return keyed('redeemCode', [normCode(v.code)], () => redeemCode(v));
  }
  // Mock only: stands in for finishing the checkout at Stripe.
  if (/\bmockFinishCheckout\b/.test(q)) return signedOut() ?? finishCheckout(v);
  return null;
}

function startCheckout(v) {
  {
    const item = itemOf(v.itemId);
    if (!item || item.deleted) return err('Not found.', 'not_found');
    if (stockLeftOf(item) === 0) return err('This item is sold out.', 'sold_out');
    if (!isAvailable(item)) return err('This item is not on sale.', 'item_unavailable');
    const login = String(v.recipient?.login ?? '').toLowerCase();
    // No recipient: for the buyer themselves, as the real API does.
    const recipient = v.recipient ? (login ? OWNERS.find((a) => a.displayName.toLowerCase() === login) : null) : ME_SUMMARY;
    if (!recipient) return err('No cyex.tv account with that name.', 'recipient_not_found');
    if (ownsAll(recipient.id, item.badgeIds, item.paintIds)) return err('They own all of that already.', 'already_owned');
    const now = new Date().toISOString();
    if (PAY_WAITS) {
      // MOCK_PAY_WAITS=1: like the real thing, the order waits for payment (PENDING); it turns PAID
      // PAY_DELAY ms later, when `order` is asked for (the webhook).
      const pending = mkOrder(ME_ID, recipient.id, item, 'PENDING', now, { paidTotalCents: null, paidCurrency: null, paidAt: null });
      ORDERS.push(pending);
      return { data: { startCheckout: { order: orderOut(pending), transactionId: pending.providerTransactionId, checkoutUrl: PAYMENT_PROVIDER === 'stripe' ? PAY_PAGE : null, environment: 'production', provider: PAYMENT_PROVIDER } } };
    }
    const order = mkOrder(ME_ID, recipient.id, item, 'PAID', now);
    ORDERS.push(order);
    giveItem(recipient.id, item, order);
    return { data: { startCheckout: { order: orderOut(order), transactionId: order.providerTransactionId, checkoutUrl: null, environment: 'production', provider: PAYMENT_PROVIDER } } };
  }
}

// The lines asked for: the old `itemIds` (for yourself) first, then `lines`.
const cartLinesOf = (v) => [
  ...(Array.isArray(v.itemIds) ? v.itemIds : []).map((itemId) => ({ itemId, recipientId: null })),
  ...(Array.isArray(v.lines) ? v.lines : []).map((l) => ({ itemId: l.itemId, recipientId: l.recipientId || null, platform: l.recipientPlatform, login: l.recipientLogin })),
];

// The cart's checkout, validated as the API does: empty, too large, a gift to yourself, duplicates (an
// item twice for one person), each recipient (can they get a gift), then each item (the message names
// it, and the recipient for a gift), then one currency. Like a single purchase the fake
// completes at once (checkoutUrl null) unless MOCK_PAY_WAITS is on, when the order waits PAY_DELAY ms
// and `order` completes it.
function startCartCheckout(lines) {
  if (!lines.length) return err('Your cart is empty.', 'cart_empty');
  if (lines.length > 25) return err('A cart holds up to 25 items.', 'cart_too_large');
  if (lines.some((l) => l.recipientId === ME_ID)) return err('You can\'t gift yourself. Put it in your cart for yourself instead.', 'self_gift');
  const keys = lines.map((l) => `${l.itemId}:${l.recipientId ?? ''}`);
  if (new Set(keys).size !== keys.length) return err('An item is in the cart more than once for the same person.', 'cart_duplicate');
  const entries = [];
  for (const l of lines) {
    const to = l.recipientId ? (NO_GIFTS.has(l.recipientId) ? null : publicAccount(l.recipientId)) : ME_SUMMARY;
    if (!to) return err('No cyex.tv account can get that gift.', 'recipient_not_found');
    if (l.recipientId && !hasLogin(to.id, l.platform, l.login)) return err(`${l.login} belongs to a different account now. Search for them again and pick them.`, 'recipient_not_found');
    const item = itemOf(l.itemId);
    if (!item || item.deleted) return err('Not found.', 'not_found');
    const left = stockLeftOf(item);
    if (left !== null && left < lines.filter((x) => x.itemId === item.id).length) return err(`${item.name} just sold out.`, 'sold_out');
    if (!isAvailable(item)) return err(`${item.name} is not on sale.`, 'item_unavailable');
    if (ownsAll(to.id, item.badgeIds, item.paintIds)) return err(to.id === ME_ID ? `You already own ${item.name}.` : `“${item.name}” is already owned by ${to.displayName}. Remove that gift from your cart.`, 'already_owned');
    entries.push({ item, to: to.id });
  }
  const items = entries.map((e) => e.item);
  if (new Set(items.map((i) => i.currency)).size > 1) return err('A cart pays in one currency.', 'cart_mixed_currency');
  const now = new Date().toISOString();
  const pending = PAY_WAITS;
  const order = mkCartOrder(ME_ID, entries, pending ? 'PENDING' : 'PAID', now, pending ? { paidTotalCents: null, paidCurrency: null, paidAt: null } : {});
  order.provider = PAYMENT_PROVIDER;
  order.providerTransactionId = `checkout_mock_cart_${order.id.slice(-4)}`;
  ORDERS.push(order);
  if (!pending) for (const [to, item] of givenBy(order)) giveItem(to, item, order);
  return { data: { startCartCheckout: { order: orderOut(order), transactionId: order.providerTransactionId, checkoutUrl: pending && PAYMENT_PROVIDER === 'stripe' ? PAY_PAGE : null, environment: 'production', provider: PAYMENT_PROVIDER } } };
}

function redeemCode(v) {
  {
    const now = Date.now();
    while (CODE_FAILS.length && now - CODE_FAILS[0] > 15 * 60 * 1000) CODE_FAILS.shift();
    if (CODE_FAILS.length >= 5) return err('Too many wrong codes. Try again in 15 min.', 'locked_out');
    const code = normCode(v.code);
    const batch = code ? CODE_BATCHES.find((b) => b.codes.some((c) => c.code === code)) : null;
    const row = batch?.codes.find((c) => c.code === code);
    if (!batch) {
      CODE_FAILS.push(now);
      return err('That code is not valid.', 'bad_code');
    }
    if (batch.disabledAt || row.disabledAt) return err('That code has been turned off.', 'code_disabled');
    if (batch.startsAt && Date.parse(batch.startsAt) > now) return err('That code doesn\u2019t work yet.', 'code_not_started');
    if (batch.expiresAt && Date.parse(batch.expiresAt) <= now) return err('That code has expired.', 'code_expired');
    const done = REDEMPTIONS.filter((r) => r.code === code && r.status === 'DONE');
    if (done.some((r) => r.accountId === ME_ID)) return err('You used that code already.', 'already_redeemed');
    const { badgeIds, paintIds } = batchCosmetics(batch);
    const days = batch.subscriptionDays;
    const trialAnswer = (r) => ({ data: { redeemCode: { name: batch.name, badges: [], paints: [], subscriptionDays: days, subscriptionEndsAt: null,
      checkout: { transactionId: r.checkoutId, checkoutUrl: `https://checkout.stripe.com/c/pay/${r.checkoutId.replace('checkout_', '')}`, environment: 'production', heldUntil: r.heldUntil, renews: batch.autoRenew !== false || renewing(), provider: 'stripe', plan: planNow(), freeUntil: headDays() ? new Date(Date.now() + (headDays() + days) * 86400_000).toISOString() : null, replaces: runs() } } } });
    // The same code again while it is held: the same checkout and the same time.
    const mine = REDEMPTIONS.find((r) => r.code === code && r.accountId === ME_ID && r.status === 'PENDING');
    if (mine) return trialAnswer(mine);
    // Each open checkout holds one use; an account's limit counts only finished ones.
    const held = REDEMPTIONS.filter((r) => r.code === code && r.status === 'PENDING').length;
    const batchHeld = REDEMPTIONS.filter((r) => r.batchId === batch.id && r.status === 'PENDING').length;
    if (done.length >= batch.usesPerCode || (batch.maxUses != null && usedOf(batch) >= batch.maxUses)) return err('That code has been used up.', 'code_used_up');
    if (batch.perAccountLimit != null && REDEMPTIONS.filter((r) => r.batchId === batch.id && r.accountId === ME_ID && r.code !== code && r.status === 'DONE').length >= batch.perAccountLimit)
      return err('You\u2019ve redeemed as many codes of this kind as you can.', 'code_limit_reached');
    if (done.length + held >= batch.usesPerCode || (batch.maxUses != null && usedOf(batch) + batchHeld >= batch.maxUses))
      return err('A checkout for this code is still being finished. If that was you, give it a few minutes. Otherwise the code is free again soon.', 'code_held');
    if (ownsAll(ME_ID, badgeIds, paintIds) && days == null) return err('You own all of that already.', 'already_owned');
    const at = new Date().toISOString();
    if (days && !batch.skipCheckout) {
      // A free trial: a Stripe checkout (ADR 0055). Nothing is given or used up until it is finished.
      // Someone who has time left goes through it too, and the days come after it (ADR 0112).
      if (pastDue()) return err('Your last payment didn’t go through. Fix it first, then redeem this code.', 'subscription_past_due');
      if (trialPending() || REDEMPTIONS.some((r) => r.accountId === ME_ID && r.status === 'PENDING')) return err('Another checkout is open. Finish it first.', 'checkout_open');
      const end = batch.expiresAt ? Date.parse(batch.expiresAt) : Infinity;
      const pending = { batchId: batch.id, codeId: row.id, code, accountId: ME_ID, status: 'PENDING', redeemedAt: at, completedAt: null,
        heldUntil: new Date(Math.min(Date.now() + HOLD_MS, end)).toISOString(), checkoutId: `checkout_mock_trial_${++checkoutSeq}` };
      REDEMPTIONS.push(pending);
      return trialAnswer(pending);
    }
    const fresh = grantAll(ME_ID, badgeIds, paintIds, 'CODE', `Code from ${batch.name} (mock data)`);
    const ends = days ? addSubscription(ME_ID, days) : null;
    REDEMPTIONS.push({ batchId: batch.id, codeId: row.id, code, accountId: ME_ID, status: 'DONE', redeemedAt: at, completedAt: at, heldUntil: null });
    return { data: { redeemCode: { name: batch.name, ...fresh, subscriptionDays: days, subscriptionEndsAt: ends, checkout: null } } };
  }
}
// Finishes the signed-in account's open checkout (of `$code`, when given): the subscription mock confirms it after the
// delay, and then the code counts as used and its rewards arrive.
function finishCheckout(v) {
  const r = REDEMPTIONS.find((x) => x.accountId === ME_ID && x.status === 'PENDING' && (!v.code || x.code === normCode(v.code)));
  if (!r) return err('No checkout is open.', 'not_found');
  if (!r.paying) {
    const batch = CODE_BATCHES.find((b) => b.id === r.batchId);
    const { badgeIds, paintIds } = batchCosmetics(batch);
    r.paying = true; // finished in time, so it is honoured however late the confirmation is
    beginTrial(headDays() + batch.subscriptionDays, () => {
      grantAll(ME_ID, badgeIds, paintIds, 'CODE', `Code from ${batch.name} (mock data)`);
      Object.assign(r, { status: 'DONE', completedAt: new Date().toISOString(), heldUntil: null });
    }, batch.autoRenew !== false || renewing());
  }
  return { data: { mockFinishCheckout: true } };
}
