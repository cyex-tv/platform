// GraphQL operations: upload standing settings. Types come from `npm run codegen` (src/lib/gql).
import { graphql } from '../gql';

// Upload standing settings (ADR 0070): the numbers everyone is held to, and their defaults.
// Public reads; the admin page also changes them (standing.settings).

export const STANDING_SETTINGS = graphql(`
  query StandingSettings {
    standingSettings {
      threshold
      floor
      decayFloor
      deniedPenalty
      removedPenalty
      decayPoints
      decayDays
      importedPoints
      step1Points
      step1UpTo
      step2Points
      step2UpTo
      step3Points
      seasonalMinPoints
      updatedAt
      updatedBy {
        id
        displayName
      }
    }
    standingSettingsDefaults {
      threshold
      floor
      decayFloor
      deniedPenalty
      removedPenalty
      decayPoints
      decayDays
      importedPoints
      step1Points
      step1UpTo
      step2Points
      step2UpTo
      step3Points
      seasonalMinPoints
    }
  }
`);

/** The few numbers the profile and the guidelines quote. */
export const STANDING_RULES = graphql(`
  query StandingRules {
    standingSettings {
      threshold
      floor
      decayFloor
      deniedPenalty
      removedPenalty
      decayPoints
      decayDays
      importedPoints
      step1Points
      step1UpTo
      step2Points
      step2UpTo
      step3Points
      seasonalMinPoints
    }
  }
`);

export const SET_STANDING_SETTINGS = graphql(`
  mutation SetStandingSettings($input: StandingSettingsInput!) {
    setStandingSettings(input: $input) {
      threshold
      floor
      decayFloor
      deniedPenalty
      removedPenalty
      decayPoints
      decayDays
      importedPoints
      step1Points
      step1UpTo
      step2Points
      step2UpTo
      step3Points
      seasonalMinPoints
      updatedAt
      updatedBy {
        id
        displayName
      }
    }
  }
`);
