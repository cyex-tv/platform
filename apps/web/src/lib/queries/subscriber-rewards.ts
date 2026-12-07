// GraphQL operations: subscriber rewards (ADR 0050). Staff bundle existing badges and paints into
// one reward per month step and give them out; subscribers see their months and the next step.
import { graphql } from '../gql';

export const SUBSCRIBER_REWARD_FIELDS = graphql(`
  fragment SubscriberRewardFields on SubscriberReward {
    id
    minMonths
    note
    state
    launchAt
    launchedAt
    endsAt
    holders
    waiting
    createdAt
    updatedAt
    items {
      kind
      id
      name
      hiddenInHub
      badge {
        ...BadgeFields
      }
      paint {
        ...PaintFields
      }
    }
  }
`);

export const SUBSCRIBER_REWARD_RUN_FIELDS = graphql(`
  fragment SubscriberRewardRunFields on SubscriberRewardRun {
    id
    trigger
    state
    rewardId
    requestedBy {
      id
      displayName
    }
    launched
    given
    accounts
    error
    createdAt
    startedAt
    finishedAt
  }
`);

export const SUBSCRIBER_REWARDS = graphql(`
  query SubscriberRewards {
    subscriberRewards {
      rewards {
        ...SubscriberRewardFields
      }
      subscribers
      waiting
      nextRunAt
      openRun {
        ...SubscriberRewardRunFields
      }
      runs {
        ...SubscriberRewardRunFields
      }
    }
  }
`);

export const SUBSCRIBER_REWARD_PREVIEW = graphql(`
  query SubscriberRewardPreview($minMonths: Int!, $items: [SubscriberRewardItemInput!]!) {
    subscriberRewardPreview(minMonths: $minMonths, items: $items) {
      accounts
      cosmetics
    }
  }
`);

export const MY_SUBSCRIBER_PROGRESS = graphql(`
  query MySubscriberProgress {
    mySubscriberProgress {
      subscribed
      months
      steps
      nextStep
    }
  }
`);

export const CREATE_SUBSCRIBER_REWARD = graphql(`
  mutation CreateSubscriberReward($input: SubscriberRewardInput!) {
    createSubscriberReward(input: $input) {
      ...SubscriberRewardFields
    }
  }
`);

export const UPDATE_SUBSCRIBER_REWARD = graphql(`
  mutation UpdateSubscriberReward($id: String!, $input: SubscriberRewardInput!) {
    updateSubscriberReward(id: $id, input: $input) {
      ...SubscriberRewardFields
    }
  }
`);

export const DELETE_SUBSCRIBER_REWARD = graphql(`
  mutation DeleteSubscriberReward($id: String!) {
    deleteSubscriberReward(id: $id)
  }
`);

export const END_SUBSCRIBER_REWARD = graphql(`
  mutation EndSubscriberReward($id: String!) {
    endSubscriberReward(id: $id) {
      ...SubscriberRewardFields
    }
  }
`);

export const SET_SUBSCRIBER_REWARD_ITEM_HIDDEN = graphql(`
  mutation SetSubscriberRewardItemHidden($rewardId: String!, $kind: CosmeticKind!, $cosmeticId: String!, $hidden: Boolean!) {
    setSubscriberRewardItemHidden(rewardId: $rewardId, kind: $kind, cosmeticId: $cosmeticId, hidden: $hidden) {
      ...SubscriberRewardFields
    }
  }
`);

export const PUSH_SUBSCRIBER_REWARD = graphql(`
  mutation PushSubscriberReward($id: String!) {
    pushSubscriberReward(id: $id) {
      ...SubscriberRewardRunFields
    }
  }
`);

export const RUN_SUBSCRIBER_REWARDS = graphql(`
  mutation RunSubscriberRewards {
    runSubscriberRewards {
      ...SubscriberRewardRunFields
    }
  }
`);
