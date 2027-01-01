// GraphQL operations: the subscription page, plans and gifts (ADR 0053). Types come from
// `npm run codegen` (src/lib/gql).
import { graphql } from '../gql';
import type {
  MySubscriptionQuery,
  HubProgressQuery,
  MyReceivedGiftsQuery,
  MySentGiftsQuery,
  StartSubscriptionCheckoutMutation,
  GiftKind,
  SubscriptionPlan,
} from '../gql/graphql';

export type { GiftKind, SubscriptionPlan };
/** SubscriptionBilling with the plan and the offers. */
export type HubBilling = MySubscriptionQuery['mySubscription'];
export type BillingState = HubBilling['state'];
export type PlanOffer = HubBilling['offers'][number];
export type GiftOffer = HubBilling['giftOffers'][number];
export type HubProgress = HubProgressQuery['mySubscriberProgress'];
export type CurrentCosmetic = HubProgress['currentCosmetics'][number];
export type ReceivedGift = MyReceivedGiftsQuery['myReceivedGifts'][number];
export type ReceivedGiftState = ReceivedGift['state'];
export type SentGift = MySentGiftsQuery['mySentGifts'][number];
export type SentGiftStatus = SentGift['status'];
/** Who gave or got a gift. */
export type GiftParty = NonNullable<SentGift['recipient']>;
export type SubscriptionCheckout = StartSubscriptionCheckoutMutation['startSubscriptionCheckout'];

export const HUB_BILLING_FIELDS = graphql(`
  fragment HubBillingFields on SubscriptionBilling {
    available
    state
    plan
    nextPlan
    nextPlanAt
    paidUntil
    renewsAt
    chargeMovedFrom
    chargeMovingTo
    nextChargeCents
    nextChargeCurrency
    canManage
    canMove
    moved
    trial
    offers {
      plan
      priceCents
      currency
    }
    giftOffers {
      kind
      months
      days
      priceCents
      currency
    }
  }
`);

export const GIFT_PARTY_FIELDS = graphql(`
  fragment GiftPartyFields on GiftParty {
    id
    displayName
    login
    platform
    avatar
  }
`);

export const MY_SUBSCRIPTION = graphql(`
  query MySubscription {
    mySubscription {
      ...HubBillingFields
    }
  }
`);

export const START_SUBSCRIPTION = graphql(`
  mutation StartSubscriptionCheckout($plan: SubscriptionPlan!) {
    startSubscriptionCheckout(plan: $plan) {
      transactionId
      checkoutUrl
      provider
      giftId
    }
  }
`);

export const MOVE_SUBSCRIPTION = graphql(`
  mutation MoveSubscription {
    moveSubscription {
      transactionId
      checkoutUrl
      provider
      giftId
    }
  }
`);

export const CANCEL_SUBSCRIPTION = graphql(`
  mutation CancelSubscription {
    cancelSubscription {
      ...HubBillingFields
    }
  }
`);

export const RESUME_SUBSCRIPTION = graphql(`
  mutation ResumeSubscription {
    resumeSubscription {
      ...HubBillingFields
    }
  }
`);

export const CHANGE_SUBSCRIPTION_PLAN = graphql(`
  mutation ChangeSubscriptionPlan($plan: SubscriptionPlan!) {
    changeSubscriptionPlan(plan: $plan) {
      ...HubBillingFields
    }
  }
`);

export const KEEP_SUBSCRIPTION_PLAN = graphql(`
  mutation KeepSubscriptionPlan {
    keepSubscriptionPlan {
      ...HubBillingFields
    }
  }
`);

export const HUB_COSMETIC_FIELDS = graphql(`
  fragment HubCosmeticFields on SubscriberRewardItem {
    kind
    id
    name
    badge {
      ...BadgeFields
    }
    paint {
      ...PaintFields
    }
  }
`);

export const HUB_PROGRESS = graphql(`
  query HubProgress {
    mySubscriberProgress {
      subscribed
      months
      steps
      nextStep
      totalDays
      currentCosmetics {
        ...HubCosmeticFields
      }
      reachedStep
      reachedCosmetics {
        ...HubCosmeticFields
      }
      nextCosmetics {
        ...HubCosmeticFields
      }
      nextStepAt
      reachedPending
      nextRunAt
      changesInSeconds
    }
  }
`);

export const MY_RECEIVED_GIFTS = graphql(`
  query MyReceivedGifts($limit: Int) {
    myReceivedGifts(limit: $limit) {
      id
      kind
      anonymous
      startsAt
      endsAt
      state
      from {
        ...GiftPartyFields
      }
    }
  }
`);

export const MY_SENT_GIFTS = graphql(`
  query MySentGifts($limit: Int) {
    mySentGifts(limit: $limit) {
      id
      kind
      anonymous
      status
      createdAt
      paidAt
      checkoutId
      recipient {
        ...GiftPartyFields
      }
    }
  }
`);

export const START_GIFT_CHECKOUT = graphql(`
  mutation StartGiftCheckout($recipientId: String!, $kind: GiftKind!, $anonymous: Boolean!, $recipientPlatform: Platform, $recipientLogin: String) {
    startGiftCheckout(recipientId: $recipientId, kind: $kind, anonymous: $anonymous, recipientPlatform: $recipientPlatform, recipientLogin: $recipientLogin) {
      transactionId
      checkoutUrl
      provider
      giftId
    }
  }
`);
