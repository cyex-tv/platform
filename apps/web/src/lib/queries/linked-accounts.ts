// Possible alt accounts and IP restrictions on the admin user page (ADR 0097).
import { graphql } from '$lib/gql';

export const IP_RESTRICTION_FIELDS = graphql(`
  fragment IpRestrictionFields on IpRestriction {
    id
    address
    kind
    reason
    endsAt
    createdAt
    createdBy
  }
`);

export const LINKED_ACCOUNTS = graphql(`
  query LinkedAccounts($accountId: String!) {
    linkedAccounts(accountId: $accountId) {
      account {
        id
        displayName
      }
      confidence
      reasons {
        kind
        address
        sameDevice
        accounts
        lastSeenAt
      }
      createdAt
      blocked
      uploadsBlocked
      deleted
    }
  }
`);

export const ACCOUNT_ADDRESSES = graphql(`
  query AccountAddresses($accountId: String!) {
    accountAddresses(accountId: $accountId) {
      address
      firstSeenAt
      lastSeenAt
      accounts
      restrictions {
        ...IpRestrictionFields
      }
    }
  }
`);

export const IP_RESTRICTIONS = graphql(`
  query IpRestrictions {
    ipRestrictions {
      ...IpRestrictionFields
    }
  }
`);

export const PLACE_IP_RESTRICTION = graphql(`
  mutation PlaceIpRestriction($input: IpRestrictionInput!) {
    placeIpRestriction(input: $input) {
      ...IpRestrictionFields
    }
  }
`);

export const LIFT_IP_RESTRICTION = graphql(`
  mutation LiftIpRestriction($id: String!) {
    liftIpRestriction(id: $id)
  }
`);
