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

export const RESOLVE_REPORT = graphql(`
  mutation ResolveReport($id: String!, $action: ReportAction!, $note: String) {
    resolveReport(id: $id, action: $action, note: $note) {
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
