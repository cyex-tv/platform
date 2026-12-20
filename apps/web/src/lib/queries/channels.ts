// GraphQL operations: channels. Types come from `npm run codegen` (src/lib/gql).
import { graphql } from '../gql';

export const CHANNEL = graphql(`
  query Channel($platform: Platform!, $login: String!) {
    channelByLogin(platform: $platform, login: $login) {
      platform
      platformChannelId
      login
      activeSetId
      separateSets
      allowPersonalEmotes
      account {
        id
        displayName
        avatar
      }
    }
  }
`);

// The sets you may make a channel's active set, grouped by owner (ADR 0048): the channel owner's,
// yours, then the accounts you edit. Empty when you may not pick its set.
export const CHANNEL_ACTIVATABLE_SETS = graphql(`
  query ChannelActivatableSets($platform: Platform!, $id: String!) {
    channelActivatableSets(platform: $platform, id: $id) {
      account {
        id
        displayName
        avatar
      }
      sets {
        id
        name
        visibility
        capacity
        slotsUsed
      }
    }
  }
`);
