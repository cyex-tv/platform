// GraphQL operations: emote name rules. Types come from `npm run codegen` (src/lib/gql).
import { graphql } from '../gql';

// Which scripts emote names may use now (public), and the switch staff turn them with
// (names.settings). Only new names are held to it.

export const NAME_RULES = graphql(`
  query NameRules {
    nameRules {
      scripts {
        id
        name
        sample
        enabled
      }
      symbols
      updatedAt
      updatedBy {
        id
        displayName
        avatar
      }
    }
  }
`);

export const SET_NAME_SCRIPTS = graphql(`
  mutation SetNameScripts($blocked: [String!]!) {
    setNameScripts(blocked: $blocked) {
      scripts {
        id
        name
        sample
        enabled
      }
      symbols
      updatedAt
      updatedBy {
        id
        displayName
        avatar
      }
    }
  }
`);
