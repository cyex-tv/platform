// Words for the gifted subscriptions on the staff account page.
import { ApiError } from '$lib/api';
import type { GiftStatus } from '$lib/gql/graphql';
import { subscriptionRefundMessage } from './subscription-payments';

type GiftLike = { status: GiftStatus; polarOrderId?: string | null; refundRequestedAt?: string | null };

export const GIFT_STATUS: Record<GiftStatus, string> = {
  PENDING: 'Waiting for payment',
  PAID: 'Paid',
  REFUNDED: 'Refunded',
  EXPIRED: 'Expired',
  MISMATCH: 'Not delivered',
  UNDELIVERABLE: 'Not delivered',
};

/** The reason behind a short status, for a second muted line and the tooltip. */
export const giftStatusDetail = (g: GiftLike): string => (g.status === 'MISMATCH' ? 'Wrong payment' : g.status === 'UNDELIVERABLE' ? 'Account gone' : g.status === 'EXPIRED' ? 'Not paid' : '');

/** Only real failures read in the danger colour; a refund or an expiry is just how it ended. */
export const giftStatusTone = (g: GiftLike): 'bad' | 'muted' | 'normal' =>
  g.refundRequestedAt && g.status !== 'REFUNDED' ? 'normal' : g.status === 'MISMATCH' || g.status === 'UNDELIVERABLE' ? 'bad' : g.status === 'REFUNDED' || g.status === 'EXPIRED' || g.status === 'PENDING' ? 'muted' : 'normal';

/** What the row says: a refund the provider hasn't confirmed yet reads "Refund requested". */
export const giftStatusText = (g: GiftLike): string => (g.refundRequestedAt && g.status !== 'REFUNDED' ? 'Refund requested' : GIFT_STATUS[g.status]);

/** A payment that was taken, not refunded and not being refunded. Pending and expired gifts have none. */
export const giftRefundable = (g: GiftLike): boolean => !!g.polarOrderId && g.status !== 'REFUNDED' && !g.refundRequestedAt;

const GIFT: Record<string, string> = {
  no_gift: 'That gift wasn’t found, or it was never paid.',
  already_refunded: 'This gift has already been refunded.',
  refund_in_progress: 'A refund of this gift is already under way. It shows as refunded once the payment provider confirms it.',
};

/** The sentence for a failed gift refund. */
export function giftRefundMessage(err: unknown): string {
  if (err instanceof ApiError && GIFT[err.code]) return GIFT[err.code];
  return subscriptionRefundMessage(err);
}
