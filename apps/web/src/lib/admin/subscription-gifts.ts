// Words for the gifted subscriptions on the staff account page.
import { ApiError } from '$lib/api';
import type { GiftStatus } from '$lib/gql/graphql';
import { subscriptionRefundMessage } from './subscription-payments';

type GiftLike = { status: GiftStatus; polarOrderId?: string | null; refundRequestedAt?: string | null };

export const GIFT_STATUS: Record<GiftStatus, string> = {
  PENDING: 'Waiting for payment',
  PAID: 'Paid',
  REFUNDED: 'Refunded',
  EXPIRED: 'Expired, not paid',
  MISMATCH: 'Paid, not delivered (wrong payment)',
  UNDELIVERABLE: 'Paid, not delivered (account gone)',
};

/** What the row says: a refund Polar hasn't confirmed yet reads "Refund requested". */
export const giftStatusText = (g: GiftLike): string => (g.refundRequestedAt && g.status !== 'REFUNDED' ? 'Refund requested' : GIFT_STATUS[g.status]);

/** Paid but nothing was given: staff are meant to refund these. */
export const giftNeedsRefund = (g: GiftLike): boolean => (g.status === 'MISMATCH' || g.status === 'UNDELIVERABLE') && !g.refundRequestedAt;

/** A payment Polar took, not refunded and not being refunded. Pending and expired gifts have none. */
export const giftRefundable = (g: GiftLike): boolean => !!g.polarOrderId && g.status !== 'REFUNDED' && !g.refundRequestedAt;

const GIFT: Record<string, string> = {
  no_gift: 'That gift wasn’t found, or it was never paid.',
  already_refunded: 'This gift has already been refunded.',
  refund_in_progress: 'A refund of this gift is already under way. It shows as refunded once Polar confirms it.',
};

/** The sentence for a failed gift refund. */
export function giftRefundMessage(err: unknown): string {
  if (err instanceof ApiError && GIFT[err.code]) return GIFT[err.code];
  return subscriptionRefundMessage(err);
}
