// GraphQL operations: campaigns (ADR 0056). Staff reward accounts that did something (imported
// emotes) with a free subscription trial through Polar; the signed-in account sees its offers,
// claims one (or picks up a checkout it didn't finish) and can put the pop-up away.
import { graphql } from '../gql';

export const CAMPAIGN_FIELDS = graphql(`
  fragment CampaignFields on Campaign {
    id
    name
    title
    body
    trigger
    reward
    trialDays
    autoRenew
    enabled
    startsAt
    endsAt
    note
    active
    triggered
    started
    claimed
    createdAt
    updatedAt
  }
`);

export const CAMPAIGNS = graphql(`
  query Campaigns {
    campaigns {
      ...CampaignFields
    }
  }
`);

export const CREATE_CAMPAIGN = graphql(`
  mutation CreateCampaign($input: CampaignInput!) {
    createCampaign(input: $input) {
      ...CampaignFields
    }
  }
`);

export const UPDATE_CAMPAIGN = graphql(`
  mutation UpdateCampaign($id: String!, $input: CampaignInput!) {
    updateCampaign(id: $id, input: $input) {
      ...CampaignFields
    }
  }
`);

export const DELETE_CAMPAIGN = graphql(`
  mutation DeleteCampaign($id: String!) {
    deleteCampaign(id: $id)
  }
`);

export const CAMPAIGN_OFFER_FIELDS = graphql(`
  fragment CampaignOfferFields on CampaignOffer {
    campaignId
    title
    body
    trigger
    reward
    trialDays
    autoRenew
    endsAt
    state
    dismissed
    reason
  }
`);

export const MY_CAMPAIGN_OFFERS = graphql(`
  query MyCampaignOffers {
    myCampaignOffers {
      ...CampaignOfferFields
    }
  }
`);

export const CLAIM_CAMPAIGN_OFFER = graphql(`
  mutation ClaimCampaignOffer($campaignId: String!) {
    claimCampaignOffer(campaignId: $campaignId) {
      transactionId
      checkoutUrl
      provider
    }
  }
`);

export const DISMISS_CAMPAIGN_OFFER = graphql(`
  mutation DismissCampaignOffer($campaignId: String!) {
    dismissCampaignOffer(campaignId: $campaignId)
  }
`);

// Campaign trigger rules (ADR 0060): JSON rules staff import, the event catalog they are written
// against, a dry run, and switching or deleting a rule.
export const CAMPAIGN_RULE_FIELDS = graphql(`
  fragment CampaignRuleFields on CampaignRule {
    id
    name
    event
    enabled
    oncePerAccount
    startsAt
    endsAt
    givesCampaignId
    givesTrigger
    json
    fired
    lastFiredAt
    createdAt
    updatedAt
  }
`);

export const CAMPAIGN_RULES = graphql(`
  query CampaignRules {
    campaignRules {
      ...CampaignRuleFields
    }
  }
`);

export const CAMPAIGN_RULE_CATALOG = graphql(`
  query CampaignRuleCatalog {
    campaignRuleCatalog {
      version
      events {
        name
        description
        template
        fields {
          name
          kind
          description
          ops
          values
        }
      }
    }
  }
`);

export const VALIDATE_CAMPAIGN_RULE = graphql(`
  query ValidateCampaignRule($json: String!) {
    validateCampaignRule(json: $json) {
      ok
      problems {
        path
        message
      }
      json
      notes
    }
  }
`);

export const IMPORT_CAMPAIGN_RULE = graphql(`
  mutation ImportCampaignRule($json: String!) {
    importCampaignRule(json: $json) {
      ...CampaignRuleFields
    }
  }
`);

export const SET_CAMPAIGN_RULE_ENABLED = graphql(`
  mutation SetCampaignRuleEnabled($id: String!, $enabled: Boolean!) {
    setCampaignRuleEnabled(id: $id, enabled: $enabled) {
      ...CampaignRuleFields
    }
  }
`);

export const DELETE_CAMPAIGN_RULE = graphql(`
  mutation DeleteCampaignRule($id: String!) {
    deleteCampaignRule(id: $id)
  }
`);
