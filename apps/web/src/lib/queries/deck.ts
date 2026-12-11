// GraphQL operations: cyex deck cosmetics on cyex.tv (ADR 0064). Types come from `npm run codegen`.
import { graphql } from '../gql';

export const DECK_COSMETICS_FIELDS = graphql(`
  fragment DeckCosmeticsFields on DeckCosmetics {
    available
    twitchId
    picked
    shown
    badges {
      id
      title
      number
      animated
      images {
        size
        url
      }
      animatedImages {
        size
        url
      }
    }
    plus {
      active
      status
      shown
      live {
        size
        url
      }
    }
  }
`);

/** Without `twitchId`, only whether the cyex deck link is set up on the server. */
export const MY_DECK_COSMETICS = graphql(`
  query MyDeckCosmetics($twitchId: String) {
    myDeckCosmetics(twitchId: $twitchId) {
      ...DeckCosmeticsFields
    }
  }
`);

export const PICK_DECK_BADGE = graphql(`
  mutation PickDeckBadge($twitchId: String!, $badge: String) {
    pickDeckBadge(twitchId: $twitchId, badge: $badge) {
      ...DeckCosmeticsFields
    }
  }
`);
