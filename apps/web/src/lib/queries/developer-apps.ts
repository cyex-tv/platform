// GraphQL operations: developer apps for staff (ADR 0100). Types come from `npm run codegen` (src/lib/gql).
import { graphql } from '../gql';

export const STAFF_DEVELOPER_APP_FIELDS = graphql(`
  fragment StaffDeveloperAppFields on StaffDeveloperApp {
    id
    clientId
    name
    description
    homepage
    owner {
      id
      displayName
      avatar
    }
    status
    scopes
    blockedScopes
    deviceSignIn
    redirectPath
    redirectUris
    createdAt
    updatedAt
    lastUsedAt
    users
    revokedAt
    revokedReason
    revokedBy {
      id
      displayName
    }
  }
`);

// Any of apps.view, apps.scopes and apps.revoke.
export const DEVELOPER_APPS = graphql(`
  query DeveloperApps($page: Int!, $perPage: Int!, $filter: DeveloperAppFilter, $sort: DeveloperAppSort!) {
    developerApps(page: $page, perPage: $perPage, filter: $filter, sort: $sort) {
      items {
        ...StaffDeveloperAppFields
      }
      total
      page
      perPage
    }
  }
`);

export const DEVELOPER_APP = graphql(`
  query DeveloperApp($id: String!) {
    developerApp(id: $id) {
      ...StaffDeveloperAppFields
    }
  }
`);

/** Numbers only: never who uses the app. */
export const DEVELOPER_APP_STATS = graphql(`
  query DeveloperAppStats($id: String!, $days: Int!) {
    developerAppStats(id: $id, days: $days) {
      users
      sessions
      activeWeek
      activeMonth
      countedFrom
      days {
        day
        requests
        signIns
        refused
      }
      scopes {
        scope
        users
        uses
      }
    }
  }
`);

// apps.revoke.
export const REVOKE_DEVELOPER_APP = graphql(`
  mutation RevokeDeveloperApp($id: String!, $reason: String) {
    revokeDeveloperApp(id: $id, reason: $reason) {
      ...StaffDeveloperAppFields
    }
  }
`);

export const RESTORE_DEVELOPER_APP = graphql(`
  mutation RestoreDeveloperApp($id: String!) {
    restoreDeveloperApp(id: $id) {
      ...StaffDeveloperAppFields
    }
  }
`);

// apps.scopes.
export const SET_DEVELOPER_APP_SCOPES = graphql(`
  mutation SetDeveloperAppScopes($id: String!, $scopes: [String!]!) {
    setDeveloperAppScopes(id: $id, scopes: $scopes) {
      ...StaffDeveloperAppFields
    }
  }
`);
