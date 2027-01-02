// GraphQL operations: your favorite emotes. Types come from `npm run codegen` (src/lib/gql).
import { graphql } from '../gql';

export const myFavoriteEmotes = graphql(`
  query MyFavoriteEmotes {
    myFavoriteEmotes {
      keys
      version
      limit
    }
  }
`);

export const changeFavoriteEmotes = graphql(`
  mutation ChangeFavoriteEmotes($add: [String!], $remove: [String!]) {
    changeFavoriteEmotes(add: $add, remove: $remove) {
      version
    }
  }
`);
