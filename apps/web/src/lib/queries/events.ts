// GraphQL operations: events. Types come from `npm run codegen` (src/lib/gql).
import { graphql } from '../gql';

// Event sets (ADR 0044): the public event page, the event sets an account holds, and Claim.
export const EVENT_PAGE = graphql(`
  query EventPage($slug: String!) {
    event(slug: $slug) {
      id
      slug
      title
      description
      banner {
        ...CosmeticImageFields
      }
      state
      claimFrom
      claimUntil
      claimRoleName
      claimOpen
      holderCount
      held
      set {
        id
        name
        capacity
        emotes {
          name
          zeroWidth
          addedAt
          emote {
            ...EmoteFields
          }
        }
      }
      badges {
        ...BadgeFields
      }
      paints {
        ...PaintFields
      }
      giftGoals {
        giftsNeeded
        countsFrom
        countsUntil
        cosmetics {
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
      }
    }
  }
`);

// Your own gifting progress toward an event's gift goals (ADR 0053). Only yours.
export const MY_EVENT_GIFT_PROGRESS = graphql(`
  query MyEventGiftProgress($eventId: String!) {
    myEventGiftProgress(eventId: $eventId) {
      gifts
      goals {
        goalId
        giftsNeeded
        gifts
        reached
      }
    }
  }
`);

// What an account holds, newest earned first: its profile shows them as cards after the personal set.
export const ACCOUNT_EVENT_SETS = graphql(`
  query AccountEventSets($accountId: String!) {
    accountEventSets(accountId: $accountId) {
      event {
        id
        slug
        title
        state
      }
      set {
        id
        name
        kind
        capacity
        slotsUsed
        emotes {
          name
          emote {
            ...EmoteFields
          }
        }
      }
      source
      earnedAt
    }
  }
`);

export const CLAIM_EVENT = graphql(`
  mutation ClaimEvent($eventId: String!) {
    claimEvent(eventId: $eventId) {
      id
      held
      holderCount
      claimOpen
    }
  }
`);
