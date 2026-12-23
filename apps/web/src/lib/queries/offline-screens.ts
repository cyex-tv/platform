// GraphQL operations: offline screens (ADR 0093). Uploading is REST (`uploadOfflineScreen` in
// $lib/api). Types come from `npm run codegen` (src/lib/gql).
import { graphql } from '../gql';

export const OFFLINE_SCREEN_FIELDS = graphql(`
  fragment OfflineScreenFields on OfflineScreen {
    id
    state
    progress
    errorCode
    error
    animated
    width
    height
    durationMs
    flashing
    createdAt
    posterUrl
    files {
      height
      url
      bytes
    }
  }
`);

export const MY_OFFLINE_SCREENS_FIELDS = graphql(`
  fragment MyOfflineScreensFields on MyOfflineScreens {
    enabled
    subscribed
    twitch
    kick
    uploadsLeft
    current {
      ...OfflineScreenFields
    }
    history {
      ...OfflineScreenFields
    }
    blocked {
      until
    }
    limits {
      maxBytes
      minDurationMs
      maxDurationMs
      minWidth
      minHeight
      maxWidth
      maxHeight
      history
      uploadsPerDay
      formats
    }
  }
`);

export const MY_OFFLINE_SCREENS = graphql(`
  query MyOfflineScreens {
    myOfflineScreens {
      ...MyOfflineScreensFields
    }
  }
`);

export const SET_OFFLINE_SCREEN = graphql(`
  mutation SetOfflineScreen($id: String) {
    setOfflineScreen(id: $id) {
      ...MyOfflineScreensFields
    }
  }
`);

export const SET_OFFLINE_SCREEN_PLATFORMS = graphql(`
  mutation SetOfflineScreenPlatforms($twitch: Boolean, $kick: Boolean) {
    setOfflineScreenPlatforms(twitch: $twitch, kick: $kick) {
      ...MyOfflineScreensFields
    }
  }
`);

export const DELETE_OFFLINE_SCREEN = graphql(`
  mutation DeleteOfflineScreen($id: String!) {
    deleteOfflineScreen(id: $id) {
      ...MyOfflineScreensFields
    }
  }
`);

export const ADMIN_OFFLINE_SCREEN_FIELDS = graphql(`
  fragment AdminOfflineScreenFields on AdminOfflineScreen {
    shown
    screens
    current {
      ...OfflineScreenFields
    }
    restriction {
      id
      until
      reason
      createdAt
      createdBy {
        id
        displayName
      }
    }
  }
`);

export const ACCOUNT_OFFLINE_SCREEN = graphql(`
  query AccountOfflineScreen($accountId: String!) {
    accountOfflineScreen(accountId: $accountId) {
      ...AdminOfflineScreenFields
    }
  }
`);

export const REMOVE_ACCOUNT_OFFLINE_SCREEN = graphql(`
  mutation RemoveAccountOfflineScreen($accountId: String!, $id: String, $reason: String!) {
    removeAccountOfflineScreen(accountId: $accountId, id: $id, reason: $reason)
  }
`);

export const RESTRICT_OFFLINE_SCREEN_UPLOADS = graphql(`
  mutation RestrictOfflineScreenUploads($accountId: String!, $reason: String!, $until: String, $removeCurrent: Boolean) {
    restrictOfflineScreenUploads(accountId: $accountId, reason: $reason, until: $until, removeCurrent: $removeCurrent) {
      ...AdminOfflineScreenFields
    }
  }
`);

export const LIFT_OFFLINE_SCREEN_RESTRICTION = graphql(`
  mutation LiftOfflineScreenRestriction($accountId: String!) {
    liftOfflineScreenRestriction(accountId: $accountId) {
      ...AdminOfflineScreenFields
    }
  }
`);

// The staff page's lists: recent and reported screens, and what staff removed (from the audit log).
export const OFFLINE_SCREEN_QUEUE = graphql(`
  query OfflineScreenQueue($tab: OfflineScreenTab!, $after: String, $perPage: Int) {
    offlineScreenQueue(tab: $tab, after: $after, perPage: $perPage) {
      next
      items {
        id
        at
        framesUrl
        shown
        openReports
        reasons
        sha256
        blocked
        account {
          id
          displayName
          avatar
        }
        removedBy {
          id
          displayName
        }
        screen {
          ...OfflineScreenFields
        }
      }
    }
  }
`);

// The files staff removed, which can't be uploaded again.
export const BLOCKED_OFFLINE_SCREENS = graphql(`
  query BlockedOfflineScreens {
    blockedOfflineScreens {
      total
      items {
        sha256
        createdAt
        createdBy {
          id
          displayName
        }
      }
    }
  }
`);

export const LIFT_OFFLINE_SCREEN_BLOCK = graphql(`
  mutation LiftOfflineScreenBlock($sha256: String!) {
    liftOfflineScreenBlock(sha256: $sha256)
  }
`);
