// GraphQL operations: seasonal emotes (ADR 0063). Types come from `npm run codegen` (src/lib/gql).
import { graphql } from '../gql';

export const SEASON_FIELDS = graphql(`
  fragment SeasonFields on Season {
    id
    key
    name
    defaultStart
    defaultEnd
    moving
    retired
    years {
      year
      startsOn
      endsOn
    }
  }
`);

// A link as a moderator sees it (`seasonal.review`).
export const SEASONAL_LINK_FIELDS = graphql(`
  fragment SeasonalLinkFields on SeasonalLink {
    id
    state
    season {
      ...SeasonFields
    }
    version {
      ...EmoteFields
    }
    original {
      ...EmoteFields
    }
    familyId
    similarity
    needsSecond
    nearIdentical
    source
    creator {
      id
      displayName
      avatar
    }
    firstReviewer {
      id
      displayName
      avatar
    }
    firstReviewedAt
    secondReviewer {
      id
      displayName
      avatar
    }
    decidedBy {
      id
      displayName
      avatar
    }
    decidedAt
    reason
    pulledAt
    openReports
    versionListed
    fileChanged
    served
    createdAt
    queuedAt
  }
`);

export const EMOTE_FAMILY_FIELDS = graphql(`
  fragment EmoteFamilyFields on EmoteFamily {
    id
    members {
      ...EmoteFields
    }
  }
`);

// Public: the seasons, by default start. `includeRetired` is for staff (seasons.manage or seasonal.review).
export const SEASONS = graphql(`
  query Seasons($includeRetired: Boolean! = false) {
    seasons(includeRetired: $includeRetired) {
      ...SeasonFields
    }
  }
`);

// Public: the approved seasonal versions on an emote's page, both directions.
export const EMOTE_SEASONAL = graphql(`
  query EmoteSeasonal($id: String!) {
    emoteSeasonal(id: $id) {
      versions {
        linkId
        season {
          ...SeasonFields
        }
        emote {
          ...EmoteFields
        }
      }
      versionOf {
        linkId
        season {
          ...SeasonFields
        }
        emote {
          ...EmoteFields
        }
      }
    }
  }
`);

// Signed in: whether you may suggest a seasonal version now, and if not, why.
export const SEASONAL_PERMIT = graphql(`
  query SeasonalPermit {
    seasonalPermit {
      allowed
      code
      message
      reviewer
      allowedFrom
    }
  }
`);

// Signed in: `versionId` is the `season` version of `originalId`; it waits for a moderator.
export const SUGGEST_SEASONAL_VERSION = graphql(`
  mutation SuggestSeasonalVersion($input: SuggestSeasonalInput!) {
    suggestSeasonalVersion(input: $input) {
      id
      state
    }
  }
`);

// Signed in: report a seasonal version shown on an emote page (1 to 500 characters); it is hidden at once.
export const REPORT_SEASONAL_LINK = graphql(`
  mutation ReportSeasonalLink($id: String!, $reason: String!) {
    reportSeasonalLink(id: $id, reason: $reason)
  }
`);

// seasonal.review: one section of the Seasonal tab.
export const SEASONAL_QUEUE = graphql(`
  query SeasonalQueue($section: SeasonalQueueSection! = PENDING, $page: Int! = 1, $perPage: Int! = 50) {
    seasonalQueue(section: $section, page: $page, perPage: $perPage) {
      total
      page
      perPage
      items {
        ...SeasonalLinkFields
      }
    }
  }
`);

export const SEASONAL_LINK = graphql(`
  query SeasonalLink($id: String!) {
    seasonalLink(id: $id) {
      link {
        ...SeasonalLinkFields
      }
      family {
        ...EmoteFamilyFields
      }
      reports {
        id
        reporter {
          id
          displayName
          avatar
        }
        reason
        state
        createdAt
        resolvedAt
      }
      otherLinks {
        ...SeasonalLinkFields
      }
    }
  }
`);

export const SEASONAL_COUNTS = graphql(`
  query SeasonalCounts {
    seasonalCounts {
      pending
      secondApproval
      reported
    }
  }
`);

export const APPROVE_SEASONAL_LINK = graphql(`
  mutation ApproveSeasonalLink($id: String!) {
    approveSeasonalLink(id: $id) {
      ...SeasonalLinkFields
    }
  }
`);

export const REJECT_SEASONAL_LINK = graphql(`
  mutation RejectSeasonalLink($id: String!, $reason: String) {
    rejectSeasonalLink(id: $id, reason: $reason) {
      ...SeasonalLinkFields
    }
  }
`);

export const UPDATE_SEASONAL_LINK = graphql(`
  mutation UpdateSeasonalLink($id: String!, $input: SeasonalLinkChange!) {
    updateSeasonalLink(id: $id, input: $input) {
      ...SeasonalLinkFields
    }
  }
`);

export const KEEP_SEASONAL_LINK = graphql(`
  mutation KeepSeasonalLink($id: String!) {
    keepSeasonalLink(id: $id) {
      ...SeasonalLinkFields
    }
  }
`);

// seasonal.review: the family (copies of one emote) an emote is in, and what may belong to it.
export const EMOTE_FAMILY = graphql(`
  query EmoteFamily($emoteId: String!) {
    emoteFamily(emoteId: $emoteId) {
      ...EmoteFamilyFields
    }
  }
`);

export const EMOTE_FAMILY_SUGGESTIONS = graphql(`
  query EmoteFamilySuggestions($emoteId: String!) {
    emoteFamilySuggestions(emoteId: $emoteId) {
      similarity
      sameFile
      emote {
        ...EmoteFields
      }
    }
  }
`);

export const ADD_EMOTE_FAMILY_MEMBER = graphql(`
  mutation AddEmoteFamilyMember($emoteId: String!, $memberId: String!) {
    addEmoteFamilyMember(emoteId: $emoteId, memberId: $memberId) {
      ...EmoteFamilyFields
    }
  }
`);

export const REMOVE_EMOTE_FAMILY_MEMBER = graphql(`
  mutation RemoveEmoteFamilyMember($emoteId: String!) {
    removeEmoteFamilyMember(emoteId: $emoteId) {
      ...EmoteFamilyFields
    }
  }
`);

export const MERGE_EMOTE_FAMILIES = graphql(`
  mutation MergeEmoteFamilies($intoEmoteId: String!, $fromEmoteId: String!) {
    mergeEmoteFamilies(intoEmoteId: $intoEmoteId, fromEmoteId: $fromEmoteId) {
      ...EmoteFamilyFields
    }
  }
`);

// seasons.manage: the season list (use `Seasons` with includeRetired), creating, changing and dating seasons.
export const CREATE_SEASON = graphql(`
  mutation CreateSeason($input: SeasonInput!) {
    createSeason(input: $input) {
      ...SeasonFields
    }
  }
`);

export const UPDATE_SEASON = graphql(`
  mutation UpdateSeason($id: String!, $input: SeasonUpdate!) {
    updateSeason(id: $id, input: $input) {
      ...SeasonFields
    }
  }
`);

export const SET_SEASON_YEAR = graphql(`
  mutation SetSeasonYear($id: String!, $year: Int!, $startsOn: String!, $endsOn: String!) {
    setSeasonYear(id: $id, year: $year, startsOn: $startsOn, endsOn: $endsOn) {
      ...SeasonFields
    }
  }
`);

export const CLEAR_SEASON_YEAR = graphql(`
  mutation ClearSeasonYear($id: String!, $year: Int!) {
    clearSeasonYear(id: $id, year: $year) {
      ...SeasonFields
    }
  }
`);

export const DELETE_SEASON = graphql(`
  mutation DeleteSeason($id: String!) {
    deleteSeason(id: $id)
  }
`);
