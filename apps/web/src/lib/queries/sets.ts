// GraphQL operations: sets. Types come from `npm run codegen` (src/lib/gql).
import { graphql } from '../gql';

// The public set page (/sets/<id>): listed and unlisted sets open for anyone; a private one only
// for its owner and editors, and for everyone else it answers as if it did not exist. A set with more
// slots than `emotesUpTo` comes without its emotes: `wholeSet` (lib/sets/whole.ts) reads those in pages.
export const PUBLIC_SET = graphql(`
  query PublicSet($id: String!, $emotesUpTo: Int) {
    set(id: $id, emotesUpTo: $emotesUpTo) {
      id
      name
      kind
      isDefault
      isExtra
      visibility
      capacity
      capacityOverride
      slotsUsed
      tags
      createdAt
      version
      owner {
        id
        displayName
        avatar
      }
      emotes {
        name
        zeroWidth
        addedAt
        emote {
          ...EmoteFields
        }
      }
    }
  }
`);

// What changed in a set since a version of it: a big one that was read before isn't read whole again.
export const SET_CHANGES = graphql(`
  query SetChanges($id: String!, $since: Int!) {
    setChanges(id: $id, since: $since) {
      version
      full
      removedNames
      added {
        ...SetMemberFields
      }
      renamed {
        ...SetMemberFields
      }
      updated {
        ...SetMemberFields
      }
    }
  }
`);

export const SET_MEMBER_FIELDS = graphql(`
  fragment SetMemberFields on SetEmote {
    name
    zeroWidth
    addedAt
    emote {
      ...EmoteFields
    }
  }
`);

// A set's editors: answered for its owner, its editors and staff (`sets.edit_any`); others get an error.
export const SET_EDITORS = graphql(`
  query SetEditors($id: String!) {
    setEditors(setId: $id) {
      id
      displayName
      avatar
    }
  }
`);

// Names of a set that the channel's 7TV, BTTV or FFZ sets (and their global sets) use too.
// On demand, for people who may edit the set; the API reads the providers and rate-limits.
export const SET_NAME_CLASHES = graphql(`
  query SetNameClashes($id: String!) {
    setNameClashes(setId: $id) {
      channel
      checked
      unavailable
      note
      clashes {
        name
        emote {
          name
          emote {
            ...EmoteFields
          }
        }
        sources {
          provider
          scope
        }
      }
    }
  }
`);

export const CLONE_SET = graphql(`
  mutation CloneSet($id: String!, $name: String, $visibility: SetVisibility) {
    cloneSet(id: $id, name: $name, visibility: $visibility) {
      copied
      skipped
      set {
        id
        name
      }
    }
  }
`);
