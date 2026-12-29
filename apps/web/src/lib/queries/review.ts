// GraphQL operations: review. Types come from `npm run codegen` (src/lib/gql).
import { graphql } from '../gql';

// Admin: review, reports, users, roles, audit.

export const ADMIN_COUNTS = graphql(`
  query AdminCounts($review: Boolean!, $reports: Boolean!, $personal: Boolean!, $bugs: Boolean!, $screens: Boolean!) {
    reviewQueue(page: 1, perPage: 1) @include(if: $review) {
      total
      counts {
        personal
      }
    }
    personalQueue: reviewQueue(page: 1, perPage: 1, filter: { tab: PERSONAL }) @include(if: $personal) {
      total
    }
    reportQueue(page: 1, perPage: 1) @include(if: $reports) {
      total
    }
    bugReportCounts @include(if: $bugs) {
      open
      inProgress
    }
    reportedOfflineScreens @include(if: $screens)
    globalSet {
      id
    }
  }
`);

export const REVIEW_QUEUE = graphql(`
  query ReviewQueue($page: Int, $perPage: Int, $filter: ReviewQueueFilter, $order: ReviewQueueOrder) {
    reviewQueue(page: $page, perPage: $perPage, filter: $filter, order: $order) {
      total
      counts {
        pending
        public
        limited
        personal
      }
      subscriberIds
      items {
        ...EmoteFields
        uploadCountry
        uploadRegion
        nameScript
        frameCount
      }
    }
  }
`);

// How the read above splits by upload region, country and name script (ADR 0046), for the
// queue's filter chips. Each list ignores its own filter. Staff only, as reviewQueue.
export const REVIEW_QUEUE_FACETS = graphql(`
  query ReviewQueueFacets($filter: ReviewQueueFilter) {
    reviewQueueFacets(filter: $filter) {
      regions {
        key
        count
      }
      countries {
        key
        count
      }
      scripts {
        key
        count
      }
    }
  }
`);

// A verdict says which name and tags the reviewer had on screen (`seenName` and `seenTags`; `seen` for many): on an
// emote where they changed since, the API refuses it (`not_pending`).
export const APPROVE = graphql(`
  mutation Approve($id: String!, $visibility: EmoteVisibility, $seenName: String, $seenTags: [String!]) {
    approveEmote(id: $id, visibility: $visibility, seenName: $seenName, seenTags: $seenTags) {
      id
      state
      visibility
    }
  }
`);

export const EMOTE_HISTORY = graphql(`
  query EmoteHistory($emoteId: String!) {
    emoteHistory(emoteId: $emoteId) {
      id
      actorId
      action
      before
      after
      createdAt
    }
  }
`);

export const EMOTE_NOTES = graphql(`
  query EmoteNotes($emoteId: String!) {
    emoteNotes(emoteId: $emoteId) {
      id
      authorId
      body
      createdAt
    }
  }
`);

export const ADD_EMOTE_NOTE = graphql(`
  mutation AddEmoteNote($emoteId: String!, $body: String!) {
    addEmoteNote(emoteId: $emoteId, body: $body) {
      id
      authorId
      body
      createdAt
    }
  }
`);

export const DELETE_EMOTE_NOTE = graphql(`
  mutation DeleteEmoteNote($id: String!) {
    deleteEmoteNote(id: $id)
  }
`);

// How the queue's uploaders' names look: the paint they show, else the colour of their most
// senior public role (nameColor, null for the default user role). Accounts with neither are
// left out.
export const REVIEW_UPLOADER_NAMES = graphql(`
  query ReviewUploaderNames($accountIds: [String!]!) {
    accountCosmetics(accountIds: $accountIds, withNameColor: true) {
      accountId
      paint {
        ...PaintFields
      }
      nameColor
    }
  }
`);

// The reason is optional: left out, null or blank rejects without one.
export const REJECT = graphql(`
  mutation Reject($id: String!, $reason: String, $seenName: String, $seenTags: [String!]) {
    rejectEmote(id: $id, reason: $reason, seenName: $seenName, seenTags: $seenTags) {
      id
      state
    }
  }
`);

// Uploader karma (ADR 0041): your own standing, and staff reading and resetting an account's.
export const MY_KARMA = graphql(`
  query MyKarma {
    myKarma {
      ...KarmaFields
    }
  }
`);

export const ACCOUNT_KARMA = graphql(`
  query AccountKarma($accountId: String!) {
    accountKarma(accountId: $accountId) {
      ...KarmaFields
    }
  }
`);

export const RESET_ACCOUNT_KARMA = graphql(`
  mutation ResetAccountKarma($accountId: String!) {
    resetAccountKarma(accountId: $accountId) {
      ...KarmaFields
    }
  }
`);

// Uploader karma history (ADR 0041, amendment 1): the recent changes and the points over time,
// for the profile's Upload standing tab. The same readers as myKarma and accountKarma.
export const KARMA_HISTORY_FIELDS = graphql(`
  fragment KarmaHistoryFields on KarmaHistory {
    events {
      at
      kind
      delta
      pointsAfter
      streakAfter
      emoteId
      emoteName
      derived
    }
    series {
      at
      points
    }
  }
`);

export const MY_KARMA_HISTORY = graphql(`
  query MyKarmaHistory($first: Int) {
    myKarma {
      ...KarmaFields
    }
    myKarmaHistory(first: $first) {
      ...KarmaHistoryFields
    }
  }
`);

export const ACCOUNT_KARMA_HISTORY = graphql(`
  query AccountKarmaHistory($accountId: String!, $first: Int) {
    accountKarma(accountId: $accountId) {
      ...KarmaFields
    }
    accountKarmaHistory(accountId: $accountId, first: $first) {
      ...KarmaHistoryFields
    }
  }
`);

export const KARMA_FIELDS = graphql(`
  fragment KarmaFields on UploaderKarma {
    points
    earnedPoints
    streak
    nextApprovalAdds
    threshold
    floor
    instantApproval
    lastApprovedAt
    nextDecayAt
    paused
  }
`);

// The staff-set "Instant approval" flag (ADR 0041, amendment 2): uploads approved instantly
// whatever the points, the rating paused. Read with uploads.grant_instant or a karma reader's
// permission; set with uploads.grant_instant.
export const ACCOUNT_INSTANT_APPROVAL = graphql(`
  query AccountInstantApproval($accountId: String!) {
    accountInstantApproval(accountId: $accountId) {
      accountId
      enabled
      since
      by
    }
  }
`);

export const SET_INSTANT_APPROVAL = graphql(`
  mutation SetInstantApproval($accountId: String!, $enabled: Boolean!) {
    setInstantApproval(accountId: $accountId, enabled: $enabled) {
      accountId
      enabled
      since
      by
    }
  }
`);
