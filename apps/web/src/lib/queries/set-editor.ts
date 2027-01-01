// GraphQL operations: set editor. Types come from `npm run codegen` (src/lib/gql).
import { graphql } from '../gql';

// A set as cards and pickers show it, never with its emotes: someone may have hundreds of sets of a thousand. A page
// asks for those of the one set it opens (PUBLIC_SET, or SET_EMOTES a page at a time).
export const SET_FIELDS = graphql(`
  fragment SetFields on EmoteSet {
    id
    name
    kind
    isDefault
    isExtra
    visibility
    capacity
    slotsUsed
    owner {
      id
      displayName
      avatar
    }
  }
`);

export const MY_SETS = graphql(`
  query MySets {
    mySets {
      ...SetFields
    }
    editorSets {
      ...SetFields
    }
    editorOf {
      account {
        id
        displayName
      }
      permissions
    }
  }
`);

// The names and ids in every set you can add to, no pictures: what the tile menu's list of sets marks, asked for when
// that list opens (no field says which of your sets hold one emote).
export const MY_SET_MEMBERS = graphql(`
  query MySetMembers {
    mySets {
      id
      emotes {
        name
        emote {
          id
        }
      }
    }
    editorSets {
      id
      emotes {
        name
        emote {
          id
        }
      }
    }
  }
`);

// One page of a set's emotes, oldest first: a card shows the first ten.
export const SET_EMOTES = graphql(`
  query SetEmotes($id: String!, $query: String, $page: Int, $perPage: Int) {
    setEmotes(id: $id, query: $query, page: $page, perPage: $perPage) {
      total
      items {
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

// Every slot of a set (names and emote ids, 200 to a page) with its capacity: the names dialog.
export const SET_SLOTS = graphql(`
  query SetSlots($id: String!, $page: Int, $perPage: Int) {
    set(id: $id) {
      id
      capacity
      slotsUsed
    }
    setEmotes(id: $id, page: $page, perPage: $perPage) {
      total
      items {
        name
        emote {
          id
        }
      }
    }
  }
`);

export const CREATE_SET = graphql(`
  mutation CreateSet($input: CreateSetInput!) {
    createSet(input: $input) {
      id
    }
  }
`);

export const UPDATE_SET = graphql(`
  mutation UpdateSet($id: String!, $input: UpdateSetInput!) {
    updateSet(id: $id, input: $input) {
      id
      name
      visibility
      capacity
      capacityOverride
      tags
    }
  }
`);

export const DELETE_SET = graphql(`
  mutation DeleteSet($id: String!) {
    deleteSet(id: $id)
  }
`);

/** What you may set a set's capacity to; null when you can't change it. */
export const SET_CAPACITY_RANGE = graphql(`
  query SetCapacityRange($id: String!) {
    setCapacityRange(id: $id) {
      min
      max
      ownerMax
      used
      staff
      unlocked
    }
  }
`);

/** What a set's page and its menu offer you: its capacity range (null: not yours to change), your grants and the channels you can point at it. */
export const SET_MENU = graphql(`
  query SetMenu($id: String!) {
    setCapacityRange(id: $id) {
      min
      max
      ownerMax
      used
      staff
      unlocked
    }
    editorOf {
      account {
        id
      }
      permissions
      allSets
      setIds
    }
    myChannels {
      platform
      platformChannelId
      login
      activeSetId
      account {
        id
      }
    }
    editorChannels {
      platform
      platformChannelId
      login
      activeSetId
      account {
        id
      }
    }
  }
`);

export const ADD_SET_EMOTE = graphql(`
  mutation AddSetEmote($setId: String!, $emoteId: String!, $input: AddSetEmoteInput) {
    addSetEmote(setId: $setId, emoteId: $emoteId, input: $input) {
      name
    }
  }
`);

// A set can hold one emote several times under different names (aliases): `name` is the slot
// (its current name) to rename or remove. The site always sends it.
export const UPDATE_SET_EMOTE = graphql(`
  mutation UpdateSetEmote($setId: String!, $emoteId: String!, $name: String, $input: UpdateSetEmoteInput!) {
    updateSetEmote(setId: $setId, emoteId: $emoteId, name: $name, input: $input) {
      name
      zeroWidth
    }
  }
`);

export const REMOVE_SET_EMOTE = graphql(`
  mutation RemoveSetEmote($setId: String!, $emoteId: String!, $name: String) {
    removeSetEmote(setId: $setId, emoteId: $emoteId, name: $name)
  }
`);

export const REMOVE_SET_EDITOR = graphql(`
  mutation RemoveSetEditor($setId: String!, $accountId: String!) {
    removeSetEditor(setId: $setId, accountId: $accountId)
  }
`);
