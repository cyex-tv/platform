// GraphQL operations: staff. Types come from `npm run codegen` (src/lib/gql).
import { graphql } from '../gql';

// The staff account dashboard and the entitlement graph (ADR 0010 amendment 2026/11/19).

export const STAFF_NOTES = graphql(`
  query StaffNotes($accountId: String!) {
    staffNotes(accountId: $accountId) {
      id
      authorId
      body
      createdAt
    }
  }
`);

export const ADD_STAFF_NOTE = graphql(`
  mutation AddStaffNote($accountId: String!, $body: String!) {
    addStaffNote(accountId: $accountId, body: $body) {
      id
      authorId
      body
      createdAt
    }
  }
`);

export const DELETE_STAFF_NOTE = graphql(`
  mutation DeleteStaffNote($id: String!) {
    deleteStaffNote(id: $id)
  }
`);

export const ACCOUNT_SESSIONS = graphql(`
  query AccountSessions($accountId: String!) {
    accountSessions(accountId: $accountId) {
      id
      kind
      device
      createdAt
      lastSeenAt
      expiresAt
    }
  }
`);

export const SUBSCRIPTION_PAYMENT_FIELDS = graphql(`
  fragment SubscriptionPaymentFields on SubscriptionPayment {
    provider
    polarOrderId
    polarSubscriptionId
    amountCents
    currency
    billingReason
    granted
    status
    paidAt
    refundRequestedAt
    refundedAt
  }
`);

export const ACCOUNT_SUBSCRIPTION_PAYMENTS = graphql(`
  query AccountSubscriptionPayments($accountId: String!) {
    accountSubscriptionPayments(accountId: $accountId) {
      ...SubscriptionPaymentFields
    }
  }
`);

export const REFUND_SUBSCRIPTION_PAYMENT = graphql(`
  mutation RefundSubscriptionPayment($polarOrderId: String!, $reason: String!) {
    refundSubscriptionPayment(polarOrderId: $polarOrderId, reason: $reason) {
      ...SubscriptionPaymentFields
    }
  }
`);

export const GRANT_SUBSCRIPTION = graphql(`
  mutation GrantSubscription($accountId: String!, $days: Int!, $reason: String!) {
    grantSubscription(accountId: $accountId, days: $days, reason: $reason) {
      id
      plan
      state
      startsAt
      endsAt
      source
    }
  }
`);

export const STAFF_GIFT_FIELDS = graphql(`
  fragment StaffGiftFields on StaffGift {
    id
    provider
    kind
    anonymous
    status
    amountCents
    currency
    polarOrderId
    checkoutId
    createdAt
    paidAt
    refundRequestedAt
    refundedAt
    buyer {
      ...GiftPartyFields
    }
    recipient {
      ...GiftPartyFields
    }
  }
`);

export const ACCOUNT_SUBSCRIPTION_GIFTS = graphql(`
  query AccountSubscriptionGifts($accountId: String!) {
    accountSubscriptionGifts(accountId: $accountId) {
      ...StaffGiftFields
    }
  }
`);

export const REFUND_SUBSCRIPTION_GIFT = graphql(`
  mutation RefundSubscriptionGift($giftId: String!, $reason: String!) {
    refundSubscriptionGift(giftId: $giftId, reason: $reason) {
      ...StaffGiftFields
    }
  }
`);

export const ACCOUNT_SUBSCRIPTIONS = graphql(`
  query AccountSubscriptions($accountId: String!) {
    accountSubscriptions(accountId: $accountId) {
      id
      plan
      state
      startsAt
      endsAt
      source
    }
  }
`);

export const GRANT_FIELDS = graphql(`
  fragment GrantFields on EntitlementGrant {
    kind
    itemId
    itemName
    accountId
    source
    reason
    grantedBy
    grantedAt
    orderId
    orderName
    orderStatus
    codeBatchId
    codeBatchName
    rewardId
    rewardMonths
    months
    revokedAt
    revokedBy
    revokeReason
    active
  }
`);

export const ENTITLEMENT_GRAPH = graphql(`
  query EntitlementGraph($accountId: String!) {
    entitlementGraph(accountId: $accountId) {
      ...GrantFields
    }
  }
`);

export const ENTITLEMENT_HOLDERS = graphql(`
  query EntitlementHolders($kind: GrantKind!, $id: String!) {
    entitlementHolders(kind: $kind, id: $id) {
      ...GrantFields
    }
  }
`);
