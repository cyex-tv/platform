// GraphQL operations: reports. Types come from `npm run codegen` (src/lib/gql).
import { graphql } from '../gql';

// The picture a picture report is about (ADR 0054): the picture, who uploaded it, whether it is
// still their current one, and whether its file is blocked already. Null once the picture is gone.
export const REPORTED_PICTURE_FIELDS = graphql(`
  fragment ReportedPictureFields on ReportedPicture {
    sha256
    current
    blocked
    account {
      id
      displayName
      avatar
    }
    picture {
      id
      state
      animated
      width
      height
      createdAt
      files {
        ...AvatarFiles
      }
    }
  }
`);

export const REPORT_FIELDS = graphql(`
  fragment ReportFields on Report {
    id
    kind
    reason
    reporterId
    state
    resolution
    createdAt
    resolvedAt
    emote {
      ...EmoteFields
    }
    picture {
      ...ReportedPictureFields
    }
    offlineScreen {
      ...OfflineScreenFields
    }
  }
`);

export const REPORT_QUEUE = graphql(`
  query ReportQueue($page: Int, $perPage: Int) {
    reportQueue(page: $page, perPage: $perPage) {
      total
      items {
        id
        kind
        reason
        reporterId
        state
        createdAt
        emote {
          ...EmoteFields
        }
        sameFile {
          id
          name
          state
          deleted
          owner {
            id
            displayName
          }
        }
        picture {
          ...ReportedPictureFields
        }
        offlineScreen {
          ...OfflineScreenFields
        }
      }
    }
  }
`);

// A rejection says which name and tags the reviewer had on screen, as on the review page.
export const RESOLVE_REPORT = graphql(`
  mutation ResolveReport($id: String!, $action: ReportAction!, $note: String, $seenName: String, $seenTags: [String!]) {
    resolveReport(id: $id, action: $action, note: $note, seenName: $seenName, seenTags: $seenTags) {
      id
      state
    }
  }
`);

export const REPORT_PICTURE = graphql(`
  mutation ReportPicture($accountId: String!, $reason: String!) {
    reportPicture(accountId: $accountId, reason: $reason) {
      id
    }
  }
`);

// The picture files takedowns blocked from being uploaded as an emote (`emotes.blocks_view`), and taking one off that
// list (`emotes.blocks_lift`): what was taken down stays down.
export const BLOCKED_EMOTE_FILES = graphql(`
  query BlockedEmoteFiles($sha256: String, $page: Int, $perPage: Int) {
    blockedEmoteFiles(sha256: $sha256, page: $page, perPage: $perPage) {
      total
      items {
        id
        sha256
        reason
        emoteId
        emoteName
        createdAt
        createdBy {
          id
          displayName
        }
      }
    }
  }
`);

export const LIFT_EMOTE_FILE_BLOCK = graphql(`
  mutation LiftEmoteFileBlock($id: String!, $reason: String) {
    liftEmoteFileBlock(id: $id, reason: $reason)
  }
`);
