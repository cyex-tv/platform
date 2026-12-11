// GraphQL operations: emote modifiers. Types come from `npm run codegen` (src/lib/gql).
import { graphql } from '../gql';

// The help page: the API's modifier table (the site carries a copy as the fallback) and a few
// still emotes to show them on.
export const EMOTE_MODIFIERS = graphql(`
  query EmoteModifiers($perPage: Int) {
    emoteModifiers {
      code
      name
      moving
    }
    searchEmotes(query: "", perPage: $perPage, animated: false) {
      items {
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
    }
  }
`);
