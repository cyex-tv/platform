// GraphQL operations: a set's season themes (ADR 0063). Types come from `npm run codegen`.
import { graphql } from '../gql';

export const SET_THEMES_FIELDS = graphql(`
  fragment SetThemesFields on SetThemes {
    setId
    themes {
      id
      name
      season {
        id
        key
        name
      }
      automatic
      timeZone
      versions
      runningUntil
    }
    activeId
    endsWithSeason
  }
`);

export const SET_THEMES = graphql(`
  query SetThemes($setId: String!) {
    setThemes(setId: $setId) {
      ...SetThemesFields
    }
  }
`);

export const SET_THEME_SLOTS = graphql(`
  query SetThemeSlots($themeId: String!) {
    setThemeSlots(themeId: $themeId) {
      name
      emote {
        ...EmoteFields
      }
      version {
        ...EmoteFields
      }
      suggestions {
        ...EmoteFields
      }
    }
  }
`);

export const CREATE_SET_THEME = graphql(`
  mutation CreateSetTheme($setId: String!, $season: String, $name: String) {
    createSetTheme(setId: $setId, season: $season, name: $name) {
      ...SetThemesFields
    }
  }
`);

export const UPDATE_SET_THEME = graphql(`
  mutation UpdateSetTheme($id: String!, $name: String, $automatic: Boolean, $timeZone: String) {
    updateSetTheme(id: $id, name: $name, automatic: $automatic, timeZone: $timeZone) {
      ...SetThemesFields
    }
  }
`);

export const SWITCH_SET_THEME = graphql(`
  mutation SwitchSetTheme($setId: String!, $themeId: String, $untilSeasonEnds: Boolean!) {
    switchSetTheme(setId: $setId, themeId: $themeId, untilSeasonEnds: $untilSeasonEnds) {
      ...SetThemesFields
    }
  }
`);

export const PICK_SET_THEME_VERSION = graphql(`
  mutation PickSetThemeVersion($themeId: String!, $name: String!, $emoteId: String) {
    pickSetThemeVersion(themeId: $themeId, name: $name, emoteId: $emoteId) {
      ...SetThemesFields
    }
  }
`);

export const DELETE_SET_THEME = graphql(`
  mutation DeleteSetTheme($id: String!) {
    deleteSetTheme(id: $id) {
      ...SetThemesFields
    }
  }
`);
