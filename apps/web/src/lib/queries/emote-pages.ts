// GraphQL operations: emote pages. Types come from `npm run codegen` (src/lib/gql).
import { graphql } from '../gql';

export const REPORT_EMOTE = graphql(`
  mutation ReportEmote($id: String!, $reason: String!) {
    reportEmote(id: $id, reason: $reason) {
      id
    }
  }
`);

export const MY_SET_NAMES = graphql(`
  query MySetNames {
    mySets {
      id
      name
      kind
      emotes {
        name
        emote {
          id
        }
      }
    }
  }
`);

// A creator's public emotes (the creator page): the search, narrowed to one owner.
export const SEARCH_BY_OWNER = graphql(`
  query SearchByOwner($owner: String!, $page: Int, $perPage: Int, $sort: EmoteSort, $after: String) {
    searchEmotes(query: "", owner: $owner, page: $page, perPage: $perPage, sort: $sort, after: $after) {
      total
      page
      perPage
      next
      items {
        ...EmoteFields
      }
    }
  }
`);

// The admin account page: the account as staff see it, its uploads, and its reports.
export const ADMIN_ACCOUNT = graphql(`
  query AdminAccount($accountId: String!) {
    adminAccount(accountId: $accountId) {
      id
      displayName
      avatar
      createdAt
      uploadsBlocked
      ticketsBlocked
      bugReportsBlocked
      blocked
      uploadsBlockedUntil
      ticketsBlockedUntil
      bugReportsBlockedUntil
      blockedUntil
      identities {
        platform
        platformUserId
        login
        displayName
        avatar
      }
    }
  }
`);

export const TRANSFER_EMOTE = graphql(`
  mutation TransferEmote($id: String!, $toAccountId: String!) {
    transferEmote(id: $id, toAccountId: $toAccountId) {
      ...EmoteFields
    }
  }
`);

export const ACCOUNT_EMOTES = graphql(`
  query AccountEmotes($accountId: String!, $page: Int, $perPage: Int, $after: String) {
    accountEmotes(accountId: $accountId, page: $page, perPage: $perPage, after: $after) {
      total
      next
      items {
        ...EmoteFields
      }
    }
  }
`);

export const ACCOUNT_REPORTS = graphql(`
  query AccountReports($accountId: String!) {
    accountReports(accountId: $accountId) {
      about {
        ...ReportFields
      }
      by {
        ...ReportFields
      }
    }
  }
`);

// A public account by id (the creator page).
export const ACCOUNT = graphql(`
  query PublicAccount($id: String!) {
    account(id: $id) {
      id
      displayName
      avatar
    }
  }
`);

// Channels that have an emote in their active set (the emote page's "Used in").
export const EMOTE_CHANNELS = graphql(`
  query EmoteChannels($id: String!, $limit: Int, $offset: Int) {
    emoteChannels(id: $id, limit: $limit, offset: $offset) {
      platform
      login
      account {
        id
        displayName
        avatar
      }
    }
  }
`);

// Staff with emotes.restore bring a deleted emote back within 7 days (the emote page's banner).
export const RESTORE_EMOTE = graphql(`
  mutation RestoreEmote($id: String!) {
    restoreEmote(id: $id) {
      id
      name
    }
  }
`);

// The emote page's Channels tab: each person once, their channels with the set holding the emote, its name there and
// when it was added.
export const EMOTE_CHANNEL_USES = graphql(`
  query EmoteChannelUses($id: String!, $limit: Int, $offset: Int) {
    emoteChannelUses(id: $id, limit: $limit, offset: $offset, perAccount: true) {
      setId
      setName
      alias
      aliases
      addedAt
      channel {
        platform
        login
        account {
          id
          displayName
          avatar
        }
      }
      others {
        setId
        setName
        alias
        aliases
        channel {
          platform
          login
        }
      }
    }
  }
`);

// The emote page's Activity tab: what happened to the emote itself (never set changes).
export const EMOTE_LIFECYCLE = graphql(`
  query EmoteLifecycle($emoteId: String!, $before: String, $limit: Int) {
    emoteLifecycle(emoteId: $emoteId, before: $before, limit: $limit) {
      next
      entries {
        id
        kind
        at
        detail
        previous
        actor {
          id
          displayName
          avatar
        }
      }
    }
  }
`);

// Decide an emote's public listing and/or personal use (ADR 0039). The edit dialog changes a
// decision already made, so it sends onlyPending: false.
export const EMOTE_REVIEW_APPROVALS = graphql(`
  mutation EmoteReviewApprovals($ids: [String!]!, $input: ApprovalsInput!, $seen: [SeenEmote!], $idempotencyKey: String) {
    reviewApprovals(ids: $ids, input: $input, seen: $seen, idempotencyKey: $idempotencyKey) {
      done
      failed {
        id
        code
        message
      }
    }
  }
`);

// Ask for the public listing of an emote kept unlisted on upload (ADR 0041, amendment 2).
export const REQUEST_EMOTE_LISTING = graphql(`
  mutation RequestEmoteListing($id: String!) {
    requestEmoteListing(id: $id) {
      ...EmoteFields
    }
  }
`);

// Merge an emote into another (ADR 0040): what it would do, then doing it. `emotes.merge`.
export const EMOTE_MERGE_PREVIEW = graphql(`
  query EmoteMergePreview($id: String!, $intoId: String!) {
    emoteMergePreview(id: $id, intoId: $intoId) {
      source {
        ...EmoteFields
      }
      target {
        ...EmoteFields
      }
      followed
      moves
      collapses {
        setId
        setName
        keptName
        droppedName
      }
      dropped
    }
  }
`);

export const MERGE_EMOTE = graphql(`
  mutation MergeEmote($id: String!, $intoId: String!) {
    mergeEmote(id: $id, intoId: $intoId) {
      sourceId
      target {
        ...EmoteFields
      }
      moved
      collapsed {
        setId
        setName
        keptName
        droppedName
      }
      dropped
    }
  }
`);
