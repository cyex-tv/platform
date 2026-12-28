// Words for the renewing subscription's payments on the staff account page.
import { ApiError } from '$lib/api';
import type { SubscriptionPaymentStatus } from '$lib/gql/graphql';
import { staffMessage } from '$lib/shop/shop';

export const PAYMENT_STATUS: Record<SubscriptionPaymentStatus, string> = {
  PAID: 'Paid',
  REFUND_REQUESTED: 'Refund requested',
  REFUNDED: 'Refunded',
};

/** What a payment was: the first one, a renewal, or one of a second subscription (nothing granted). */
export function paymentKind(p: { billingReason?: string | null; granted: boolean }): string {
  if (!p.granted) return 'Second subscription, nothing granted';
  if (p.billingReason === 'subscription_create') return 'First payment';
  if (p.billingReason === 'subscription_cycle') return 'Renewal';
  return 'Payment';
}

const SUBSCRIPTION: Record<string, string> = {
  already_refunded: 'This payment has already been refunded.',
  refund_in_progress: 'A refund of this payment is already under way. It shows as refunded once the payment provider confirms it.',
  refund_unavailable: 'Refunds are unavailable; the payment provider isn’t configured on this server. Nothing was changed.',
  not_found: 'That payment wasn’t found.',
};

/** The sentence for a failed subscription refund. */
export function subscriptionRefundMessage(err: unknown): string {
  if (err instanceof ApiError && SUBSCRIPTION[err.code]) return SUBSCRIPTION[err.code];
  // Says whether the provider refused (nothing changed) or didn't answer (it may still go through).
  if (err instanceof ApiError && err.code === 'refund_failed') return err.message;
  return staffMessage(err);
}
