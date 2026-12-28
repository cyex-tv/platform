// Emote slot settings (ADR 0103).
import { graphql } from '$lib/gql';

/** Just the numbers, for copy that quotes them. Public. */
export const EMOTE_SLOT_RULES = graphql(`
  query EmoteSlotRules {
    emoteSlotSettings {
      base
      step
      max
    }
  }
`);

/** The admin page: who saved them shows only to staff. */
export const EMOTE_SLOT_SETTINGS = graphql(`
  query EmoteSlotSettings {
    emoteSlotSettings {
      base
      step
      max
      updatedAt
      updatedBy {
        id
        displayName
      }
    }
  }
`);

/** What saving these numbers would raise. slots.view or slots.manage. */
export const EMOTE_SLOT_PREVIEW = graphql(`
  query EmoteSlotPreview($input: EmoteSlotSettingsInput!) {
    emoteSlotPreview(input: $input) {
      accounts
      sets
      kept
    }
  }
`);

/** slots.manage. */
export const SET_EMOTE_SLOT_SETTINGS = graphql(`
  mutation SetEmoteSlotSettings($input: EmoteSlotSettingsInput!) {
    setEmoteSlotSettings(input: $input) {
      settings {
        base
        step
        max
        updatedAt
        updatedBy {
          id
          displayName
        }
      }
      accounts
      sets
    }
  }
`);
