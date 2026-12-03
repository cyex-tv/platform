// GraphQL operations: the subscription page, plans and gifts (plan: .claude/runs/2026-12-02-overnight/
// plan-subscription-hub.md, section 3). The backend package adds these fields to the schema and
// regenerates `lib/gql`; until then the documents are written by hand here, as TypedDocumentStrings
// with hand-written types. Swapping to generated types later is mechanical: wrap each text in
// `graphql(...)`, delete the block below and import the generated `*Query` / `*Mutation` types.
import { TypedDocumentString, type BadgeFieldsFragment, type PaintFieldsFragment } from '$lib/gql/graphql';

// until codegen has these ------------------------------------------------------------------------
export type SubscriptionPlan = 'MONTHLY' | 'YEARLY';
export type GiftKind = 'MONTH' | 'YEAR';
export type SubscriptionState = 'NONE' | 'ACTIVE' | 'CANCELING' | 'PAST_DUE' | 'ENDED';
export type PlanOffer = { plan: SubscriptionPlan; priceCents: number; currency: string };
export type GiftOffer = { kind: GiftKind; months: number; days: number; priceCents: number; currency: string };

/** SubscriptionBilling with the plan and the offers (plan: SubscriptionBilling gains plan, offers, giftOffers). */
export type HubBilling = {
  available: boolean;
  state: SubscriptionState;
  plan: SubscriptionPlan | null;
  paidUntil: string | null;
  renewsAt: string | null;
  canManage: boolean;
  /** Only the plans that are set up. */
  offers: PlanOffer[];
  /** Only the gifts that are set up. */
  giftOffers: GiftOffer[];
};

/** Who gave or got a gift. */
export type GiftParty = { id: string; displayName: string; login: string; platform: string; avatar: string | null };
export type ReceivedGiftState = 'RUNNING' | 'QUEUED' | 'ENDED' | 'REFUNDED';
export type ReceivedGift = {
  id: string;
  kind: GiftKind;
  /** Null when the gift is anonymous. */
  from: GiftParty | null;
  anonymous: boolean;
  startsAt: string;
  endsAt: string;
  state: ReceivedGiftState;
};
export type SentGiftStatus = 'PENDING' | 'PAID' | 'REFUNDED' | 'EXPIRED' | 'MISMATCH' | 'UNDELIVERABLE';
export type SentGift = {
  id: string;
  kind: GiftKind;
  recipient: GiftParty | null;
  anonymous: boolean;
  status: SentGiftStatus;
  createdAt: string;
  paidAt: string | null;
  checkoutId: string;
};
export type CurrentCosmetic = { kind: 'BADGE' | 'PAINT'; id: string; name: string; badge: BadgeFieldsFragment | null; paint: PaintFieldsFragment | null };
/** SubscriberProgress with the total days and this month's cosmetics. */
export type HubProgress = {
  subscribed: boolean;
  months: number;
  steps: number[];
  nextStep: number | null;
  totalDays: number;
  currentCosmetics: CurrentCosmetic[];
};
export type SubscriptionCheckout = { transactionId: string; checkoutUrl: string; provider: string; giftId: string | null };
// ------------------------------------------------------------------------------------------------

const doc = <R, V>(text: string) => new TypedDocumentString<R, V>(text);

const BILLING = `
  available
  state
  plan
  paidUntil
  renewsAt
  canManage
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
  }`;

const IMAGE = `
    id
    kind
    host
    animated
    ready
    width
    height
    files {
      name
      width
      height
      isStatic
    }`;

const PARTY = `
    id
    displayName
    login
    platform
    avatar`;

export const HUB_BILLING = doc<{ mySubscription: HubBilling }, Record<string, never>>(`
  query HubBilling {
    mySubscription {${BILLING}
    }
  }
`);

export const HUB_START_SUBSCRIPTION = doc<{ startSubscriptionCheckout: SubscriptionCheckout }, { plan: SubscriptionPlan }>(`
  mutation HubStartSubscription($plan: SubscriptionPlan!) {
    startSubscriptionCheckout(plan: $plan) {
      transactionId
      checkoutUrl
      provider
      giftId
    }
  }
`);

export const HUB_CANCEL_SUBSCRIPTION = doc<{ cancelSubscription: HubBilling }, Record<string, never>>(`
  mutation HubCancelSubscription {
    cancelSubscription {${BILLING}
    }
  }
`);

export const HUB_RESUME_SUBSCRIPTION = doc<{ resumeSubscription: HubBilling }, Record<string, never>>(`
  mutation HubResumeSubscription {
    resumeSubscription {${BILLING}
    }
  }
`);

export const HUB_PROGRESS = doc<{ mySubscriberProgress: HubProgress }, Record<string, never>>(`
  query HubProgress {
    mySubscriberProgress {
      subscribed
      months
      steps
      nextStep
      totalDays
      currentCosmetics {
        kind
        id
        name
        badge {
          id
          name
          tooltip
          requiresSubscription
          image {${IMAGE}
          }
        }
        paint {
          id
          name
          kind
          requiresSubscription
          angle
          repeat
          shape
          color
          stops {
            at
            color
          }
          shadows {
            x
            y
            radius
            color
          }
          image {${IMAGE}
          }
        }
      }
    }
  }
`);

export const MY_RECEIVED_GIFTS = doc<{ myReceivedGifts: ReceivedGift[] }, { limit?: number }>(`
  query MyReceivedGifts($limit: Int) {
    myReceivedGifts(limit: $limit) {
      id
      kind
      anonymous
      startsAt
      endsAt
      state
      from {${PARTY}
      }
    }
  }
`);

export const MY_SENT_GIFTS = doc<{ mySentGifts: SentGift[] }, { limit?: number }>(`
  query MySentGifts($limit: Int) {
    mySentGifts(limit: $limit) {
      id
      kind
      anonymous
      status
      createdAt
      paidAt
      checkoutId
      recipient {${PARTY}
      }
    }
  }
`);

export const START_GIFT_CHECKOUT = doc<{ startGiftCheckout: SubscriptionCheckout }, { recipientId: string; kind: GiftKind; anonymous: boolean }>(`
  mutation StartGiftCheckout($recipientId: String!, $kind: GiftKind!, $anonymous: Boolean!) {
    startGiftCheckout(recipientId: $recipientId, kind: $kind, anonymous: $anonymous) {
      transactionId
      checkoutUrl
      provider
      giftId
    }
  }
`);

/** The session's own flag for the header: `me { subscribed }` (Me gains subscribed: Boolean!). */
export const MY_SUBSCRIBED = doc<{ me: { id: string; subscribed: boolean } | null }, Record<string, never>>(`
  query MySubscribed {
    me {
      id
      subscribed
    }
  }
`);
