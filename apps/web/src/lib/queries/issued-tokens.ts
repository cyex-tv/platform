// API tokens staff made for an account (ADR 0091): your own list, showing one once and revoking it,
// and the staff side (users.api_tokens). The token itself comes back only from the reveal, to its
// owner; staff never get it.
import { graphql } from '../gql';

export const ISSUED_TOKEN_FIELDS = graphql(`
  fragment IssuedTokenFields on IssuedToken {
    id
    name
    createdAt
    expiresAt
    expired
    revealedAt
    lastUsedAt
  }
`);

export const MY_ISSUED_TOKENS = graphql(`
  query MyIssuedTokens {
    myIssuedTokens {
      ...IssuedTokenFields
    }
  }
`);

export const REVEAL_ISSUED_TOKEN = graphql(`
  mutation RevealIssuedToken($id: String!) {
    revealIssuedToken(id: $id) {
      token
      issuedToken {
        ...IssuedTokenFields
      }
    }
  }
`);

export const REVOKE_ISSUED_TOKEN = graphql(`
  mutation RevokeIssuedToken($id: String!) {
    revokeIssuedToken(id: $id)
  }
`);

export const ACCOUNT_ISSUED_TOKENS = graphql(`
  query AccountIssuedTokens($accountId: String!) {
    accountIssuedTokens(accountId: $accountId) {
      ...IssuedTokenFields
      createdById
    }
  }
`);

export const CREATE_ISSUED_TOKEN = graphql(`
  mutation CreateIssuedToken($accountId: String!, $input: IssuedTokenInput!) {
    createIssuedToken(accountId: $accountId, input: $input) {
      ...IssuedTokenFields
      createdById
    }
  }
`);

export const DELETE_ISSUED_TOKEN = graphql(`
  mutation DeleteIssuedToken($id: String!) {
    deleteIssuedToken(id: $id)
  }
`);
