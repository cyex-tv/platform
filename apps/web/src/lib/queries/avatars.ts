// GraphQL operations: custom profile pictures (ADR 0051). Uploading is REST (`uploadAvatar` in
// $lib/api). Types come from `npm run codegen` (src/lib/gql).
import { graphql } from '../gql';

export const AVATAR_FILES = graphql(`
  fragment AvatarFiles on CustomAvatar {
    animated
    animatedPreferred
    staticUrl
    animatedUrl
    sizes {
      size
      staticUrl
      animatedUrl
    }
  }
`);

export const AVATAR_PICTURE = graphql(`
  fragment AvatarPictureFields on AvatarPicture {
    id
    state
    error
    animated
    width
    height
    createdAt
    files {
      ...AvatarFiles
    }
  }
`);

export const MY_AVATARS_FIELDS = graphql(`
  fragment MyAvatarsFields on MyAvatars {
    subscribed
    currentId
    animated
    fallbackPlatform
    fallbackAvatar
    blocked {
      until
    }
    limits {
      maxBytes
      maxSide
      maxFrames
      maxDurationMs
      history
      uploadsPerHour
    }
    pictures {
      ...AvatarPictureFields
    }
  }
`);

export const MY_AVATARS = graphql(`
  query MyAvatars {
    myAvatars {
      ...MyAvatarsFields
    }
  }
`);

export const SET_AVATAR = graphql(`
  mutation SetAvatar($id: String) {
    setAvatar(id: $id) {
      ...MyAvatarsFields
    }
  }
`);

export const SET_AVATAR_ANIMATED = graphql(`
  mutation SetAvatarAnimated($animated: Boolean!) {
    setAvatarAnimated(animated: $animated) {
      ...MyAvatarsFields
    }
  }
`);

export const DELETE_AVATAR = graphql(`
  mutation DeleteAvatar($id: String!) {
    deleteAvatar(id: $id) {
      ...MyAvatarsFields
    }
  }
`);

export const ADMIN_AVATAR_FIELDS = graphql(`
  fragment AdminAvatarFields on AdminAvatar {
    shown
    pictures
    current {
      ...AvatarPictureFields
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

export const ACCOUNT_AVATAR = graphql(`
  query AccountAvatar($accountId: String!) {
    accountAvatar(accountId: $accountId) {
      ...AdminAvatarFields
    }
  }
`);

export const REMOVE_ACCOUNT_AVATAR = graphql(`
  mutation RemoveAccountAvatar($accountId: String!, $reason: String!) {
    removeAccountAvatar(accountId: $accountId, reason: $reason)
  }
`);

export const RESTRICT_AVATAR_UPLOADS = graphql(`
  mutation RestrictAvatarUploads($accountId: String!, $reason: String!, $until: String, $removeCurrent: Boolean) {
    restrictAvatarUploads(accountId: $accountId, reason: $reason, until: $until, removeCurrent: $removeCurrent) {
      ...AdminAvatarFields
    }
  }
`);

export const LIFT_AVATAR_RESTRICTION = graphql(`
  mutation LiftAvatarRestriction($accountId: String!) {
    liftAvatarRestriction(accountId: $accountId) {
      ...AdminAvatarFields
    }
  }
`);

// The picture files staff removed, which can't be uploaded again (ADR 0054).
export const BLOCKED_PICTURES = graphql(`
  query BlockedPictures {
    blockedPictures {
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

export const LIFT_PICTURE_BLOCK = graphql(`
  mutation LiftPictureBlock($sha256: String!) {
    liftPictureBlock(sha256: $sha256)
  }
`);
