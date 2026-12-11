// GraphQL operations: emote modifiers. Types come from `npm run codegen` (src/lib/gql).
import { graphql } from '../gql';

// The help page: the API's modifier table (the site carries a copy as the fallback), the chosen
// example emotes, and a few still emotes to fall back on when those are gone.
export const EMOTE_MODIFIERS = graphql(`
  query EmoteModifiers($ids: [ID!]!, $perPage: Int) {
    emoteModifiers {
      code
      name
      moving
    }
    featured: emotes(ids: $ids) {
      ...ModifierExample
    }
    searchEmotes(query: "", perPage: $perPage, animated: false) {
      items {
        ...ModifierExample
      }
    }
  }

  fragment ModifierExample on Emote {
    id
    name
    host
    animated
    processing
    flags {
      wide
      zeroWidth
    }
    files {
      name
      width
      height
      isStatic
    }
  }
`);
