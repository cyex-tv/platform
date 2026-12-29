// GraphQL operations: the staff side of events (ADR 0044): list, details, make, change, delete,
// give and take back event sets, and who holds them. The public event page is in `events.ts`.
import { graphql } from '../gql';

/** An event in a list: without the emotes of its set, which would be too many together. */
export const ADMIN_EVENT_ROW = graphql(`
  fragment AdminEventRow on EmoteEvent {
    id
    slug
    title
    description
    state
    claimFrom
    claimUntil
    claimRoleId
    claimRoleName
    claimOpen
    holderCount
    createdAt
    updatedAt
    set {
      id
      name
      capacity
      slotsUsed
    }
    banner {
      ...CosmeticImageFields
    }
    badges {
      id
      name
    }
    paints {
      id
      name
    }
  }
`);

export const ADMIN_EVENT_FIELDS = graphql(`
  fragment AdminEventFields on EmoteEvent {
    ...AdminEventRow
    set {
      emotes {
        name
        emote {
          id
          name
        }
      }
    }
  }
`);

export const ADMIN_EVENTS = graphql(`
  query AdminEvents($state: EventState) {
    events(state: $state) {
      ...AdminEventRow
    }
  }
`);

/** One event by slug or ID, with the event set and what it gives. */
export const ADMIN_EVENT = graphql(`
  query AdminEvent($slug: String!) {
    event(slug: $slug) {
      ...AdminEventFields
    }
  }
`);

export const CREATE_EVENT = graphql(`
  mutation CreateEvent($input: CreateEvent!) {
    createEvent(input: $input) {
      ...AdminEventFields
    }
  }
`);

export const UPDATE_EVENT = graphql(`
  mutation UpdateEvent($id: String!, $input: UpdateEvent!) {
    updateEvent(id: $id, input: $input) {
      ...AdminEventFields
    }
  }
`);

export const DELETE_EVENT = graphql(`
  mutation DeleteEvent($id: String!) {
    deleteEvent(id: $id)
  }
`);

export const GRANT_EVENT_SET = graphql(`
  mutation GrantEventSet($eventId: String!, $accountId: String!, $reason: String) {
    grantEventSet(eventId: $eventId, accountId: $accountId, reason: $reason)
  }
`);

export const GRANT_EVENT_SET_LIST = graphql(`
  mutation GrantEventSetList($eventId: String!, $input: EventListGrant!) {
    grantEventSetList(eventId: $eventId, input: $input) {
      granted
      already
      notFound
      refused
    }
  }
`);

export const REVOKE_EVENT_SET = graphql(`
  mutation RevokeEventSet($eventId: String!, $accountId: String!, $reason: String) {
    revokeEventSet(eventId: $eventId, accountId: $accountId, reason: $reason)
  }
`);

/** Takes back the set and every badge and paint the event gave one account, in one go. */
export const REVOKE_EVENT_EVERYTHING = graphql(`
  mutation RevokeEventEverything($eventId: String!, $accountId: String!, $reason: String) {
    revokeEventEverything(eventId: $eventId, accountId: $accountId, reason: $reason) {
      set
      badgeIds
      paintIds
    }
  }
`);

export const EVENT_HOLDERS = graphql(`
  query EventHolders($eventId: String!, $search: String, $page: Int, $perPage: Int) {
    eventHolders(eventId: $eventId, search: $search, page: $page, perPage: $perPage) {
      total
      items {
        account {
          id
          displayName
        }
        source
        reason
        grantedBy {
          id
          displayName
        }
        grantedAt
        badgeIds
        paintIds
      }
    }
  }
`);

// Event gift goals (ADR 0053): what gifting subscriptions during an event unlocks.
export const EVENT_GIFT_GOAL_FIELDS = graphql(`
  fragment EventGiftGoalFields on EventGiftGoal {
    id
    eventId
    giftsNeeded
    countsFrom
    countsUntil
    note
    reached
    createdAt
    updatedAt
    items {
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
`);

export const EVENT_GIFT_GOALS = graphql(`
  query EventGiftGoals($eventId: String!) {
    eventGiftGoals(eventId: $eventId) {
      ...EventGiftGoalFields
    }
  }
`);

export const CREATE_EVENT_GIFT_GOAL = graphql(`
  mutation CreateEventGiftGoal($eventId: String!, $input: EventGiftGoalInput!) {
    createEventGiftGoal(eventId: $eventId, input: $input) {
      ...EventGiftGoalFields
    }
  }
`);

export const UPDATE_EVENT_GIFT_GOAL = graphql(`
  mutation UpdateEventGiftGoal($id: String!, $input: EventGiftGoalInput!) {
    updateEventGiftGoal(id: $id, input: $input) {
      ...EventGiftGoalFields
    }
  }
`);

export const DELETE_EVENT_GIFT_GOAL = graphql(`
  mutation DeleteEventGiftGoal($id: String!) {
    deleteEventGiftGoal(id: $id)
  }
`);
