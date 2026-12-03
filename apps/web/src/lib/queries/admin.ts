// GraphQL operations: admin maintenance. Types come from `npm run codegen` (src/lib/gql).
import { graphql } from '../gql';

export const START_AVIF_BACKFILL = graphql(`
  mutation StartAvifBackfill {
    startAvifBackfill
  }
`);
