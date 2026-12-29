// GraphQL operations: cosmetics. Types come from `npm run codegen` (src/lib/gql).
import { graphql } from '../gql';

// Chat cosmetics (ADR 0015): badges and name paints. The dev mock answers only the cosmetics part
// of an operation, so these stay in operations of their own.

export const COSMETIC_IMAGE_FIELDS = graphql(`
  fragment CosmeticImageFields on CosmeticImage {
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
    }
  }
`);

export const BADGE_FIELDS = graphql(`
  fragment BadgeFields on Badge {
    id
    name
    tooltip
    requiresSubscription
    createdAt
    image {
      ...CosmeticImageFields
    }
  }
`);

export const PAINT_FIELDS = graphql(`
  fragment PaintFields on Paint {
    id
    name
    kind
    requiresSubscription
    createdAt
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
    image {
      ...CosmeticImageFields
    }
  }
`);

export const COSMETICS = graphql(`
  query Cosmetics {
    cosmetics {
      badges {
        ...BadgeFields
      }
      paints {
        ...PaintFields
      }
      fonts {
        id
        name
        url
      }
    }
  }
`);

export const USER_COSMETICS = graphql(`
  query UserCosmetics($platform: Platform!, $userIds: [String!]!) {
    userCosmetics(platform: $platform, userIds: $userIds) {
      platformUserId
      badgeId
      paintId
      fontId
    }
  }
`);

// What accounts show (badge and paint, in full), by account id: public, up to 100 at once. With
// the colour of each one's most senior public role (`nameColor`), so a name without a paint is drawn
// in it; `withNameColor` also lists accounts with only that colour.
export const ACCOUNT_COSMETICS = graphql(`
  query AccountCosmetics($accountIds: [String!]!) {
    accountCosmetics(accountIds: $accountIds, withNameColor: true) {
      accountId
      badge {
        ...BadgeFields
      }
      paint {
        ...PaintFields
      }
      fontId
      nameColor
    }
  }
`);

// An account's public profile: logins, public roles, each channel's active set, member since.
export const ACCOUNT_PROFILE = graphql(`
  query AccountProfile($accountId: String!) {
    accountProfile(accountId: $accountId) {
      account {
        id
        displayName
        avatar
        avatarCustom {
          animated
        }
      }
      identities {
        platform
        login
        displayName
        platformUserId
      }
      roles {
        id
        name
        color
      }
      roleColor
      activeSets {
        platform
        login
        setId
        setName
      }
      editors {
        id
        displayName
        avatar
      }
      createdAt
    }
  }
`);

// Every badge and paint an account owns: public, for its profile's Cosmetics tab.
export const COSMETIC_COLLECTION = graphql(`
  query CosmeticCollection($accountId: String!) {
    cosmeticCollection(accountId: $accountId) {
      accountId
      badges {
        ...BadgeFields
      }
      paints {
        ...PaintFields
      }
    }
  }
`);

export const MY_COSMETICS = graphql(`
  query MyCosmetics($accountId: String) {
    myCosmetics(accountId: $accountId) {
      account {
        id
        displayName
        avatar
      }
      badges {
        ...BadgeFields
      }
      paints {
        ...PaintFields
      }
      badgeId
      paintId
      fontId
      canUseFonts
      subscribed
      subscriptionEndsAt
      lockedBadgeIds
      lockedPaintIds
      rewardBadgeIds
      rewardPaintIds
    }
  }
`);

// One operation per field: a declared variable that isn't sent reads as null on the API, so an
// operation naming both fields would clear the one not being changed.
export const SELECT_BADGE = graphql(`
  mutation SelectBadge($badgeId: String, $ownerId: String) {
    selectCosmetics(badgeId: $badgeId, ownerId: $ownerId) {
      badgeId
      paintId
    }
  }
`);

export const SELECT_PAINT = graphql(`
  mutation SelectPaint($paintId: String, $ownerId: String) {
    selectCosmetics(paintId: $paintId, ownerId: $ownerId) {
      badgeId
      paintId
    }
  }
`);

export const SELECT_FONT = graphql(`
  mutation SelectFont($fontId: String, $ownerId: String) {
    selectCosmetics(fontId: $fontId, ownerId: $ownerId) {
      fontId
    }
  }
`);

export const COSMETIC_IMAGE = graphql(`
  query CosmeticImage($id: String!) {
    cosmeticImage(id: $id) {
      ...CosmeticImageFields
    }
  }
`);

/** How many own each badge and paint, "all cosmetics" accounts included. */
export const COSMETIC_COUNTS = graphql(`
  query CosmeticCounts {
    cosmeticCounts {
      badges {
        id
        owners
      }
      paints {
        id
        owners
      }
    }
  }
`);

export const ENTITLEMENTS = graphql(`
  query Entitlements($kind: CosmeticKind!, $accountId: String, $cosmeticId: String, $page: Int, $perPage: Int) {
    cosmeticEntitlements(kind: $kind, accountId: $accountId, cosmeticId: $cosmeticId, page: $page, perPage: $perPage) {
      total
      items {
        account {
          id
          displayName
          avatar
        }
        kind
        cosmeticId
        source
        reason
        grantedBy {
          id
          displayName
        }
        grantedAt
      }
    }
  }
`);

export const CREATE_BADGE = graphql(`
  mutation CreateBadge($input: CreateBadgeInput!) {
    createBadge(input: $input) {
      ...BadgeFields
    }
  }
`);

export const UPDATE_BADGE = graphql(`
  mutation UpdateBadge($id: String!, $input: UpdateBadgeInput!) {
    updateBadge(id: $id, input: $input) {
      ...BadgeFields
    }
  }
`);

/** What our own pages call some badges (ADR 0109): not their names, never for chat previews. */
export const BADGE_SITE_NAMES = graphql(`
  query BadgeSiteNames {
    badgeSiteNames {
      badgeId
      siteName
    }
  }
`);

export const SET_BADGE_SITE_NAME = graphql(`
  mutation SetBadgeSiteName($badgeId: String!, $siteName: String) {
    setBadgeSiteName(badgeId: $badgeId, siteName: $siteName) {
      badgeId
      siteName
    }
  }
`);

export const REMAKE_COSMETIC_IMAGE = graphql(`
  mutation RemakeCosmeticImage($id: String!) {
    remakeCosmeticImage(id: $id) {
      ...CosmeticImageFields
    }
  }
`);

export const DELETE_BADGE = graphql(`
  mutation DeleteBadge($id: String!) {
    deleteBadge(id: $id)
  }
`);

export const SET_COSMETIC_REQUIRES_SUBSCRIPTION = graphql(`
  mutation SetCosmeticRequiresSubscription($kind: CosmeticKind!, $id: String!, $required: Boolean!) {
    setCosmeticRequiresSubscription(kind: $kind, id: $id, required: $required)
  }
`);

export const DELETE_PAINT = graphql(`
  mutation DeletePaint($id: String!) {
    deletePaint(id: $id)
  }
`);

export const GRANT_COSMETIC = graphql(`
  mutation GrantCosmetic($input: GrantCosmeticInput!) {
    grantCosmetic(input: $input) {
      cosmeticId
    }
  }
`);

export const REVOKE_COSMETIC = graphql(`
  mutation RevokeCosmetic($accountId: String!, $kind: CosmeticKind!, $cosmeticId: String!, $reason: String) {
    revokeCosmetic(accountId: $accountId, kind: $kind, cosmeticId: $cosmeticId, reason: $reason)
  }
`);

export const ACCOUNT_ALL_COSMETICS = graphql(`
  query AccountAllCosmetics($accountId: String!) {
    accountAllCosmetics(accountId: $accountId) {
      accountId
      enabled
      since
      by
    }
  }
`);

export const SET_ALL_COSMETICS = graphql(`
  mutation SetAllCosmetics($accountId: String!, $enabled: Boolean!) {
    setAllCosmetics(accountId: $accountId, enabled: $enabled) {
      accountId
      enabled
      since
      by
    }
  }
`);
