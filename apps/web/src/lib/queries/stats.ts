// GraphQL operations: site statistics. Types come from `npm run codegen` (src/lib/gql).
import { graphql } from '../gql';

// The statistics page (ADR 0072, stats.view): every day of the range and as many before, and the
// emotes in the most channels. Money is its own read (stats.view and shop.orders).

export const STAT_DAY_FIELDS = graphql(`
  fragment StatDayFields on StatDay {
    day
    accountsNew
    accountsTotal
    linksTwitch
    linksKick
    linksDiscord
    identitiesTwitch
    identitiesKick
    identitiesDiscord
    activeAccounts
    visitors
    emotesUploaded
    emotesImported
    emotesApproved
    emotesRejected
    emotesLive
    setAdds
    setRemoves
    slotsTotal
    channelAdds
    channelRemoves
    channelsNew
    channelsTotal
    setsNew
    setsTotal
    reportsNew
  }
`);

export const SITE_STATS = graphql(`
  query SiteStats($days: Int) {
    siteStats(days: $days) {
      rangeDays
      from
      to
      updatedAt
      activeSince
      visitorsSince
      days {
        ...StatDayFields
      }
      previousDays {
        ...StatDayFields
      }
      topEmotes {
        channels
        sets
        emote {
          id
          name
          host
          animated
          files {
            name
            format
            scale
            width
            height
            size
            isStatic
          }
        }
      }
      mostAdded {
        channelsAdded
        channelsRemoved
        emote {
          id
          name
          host
          animated
          files {
            name
            format
            scale
            width
            height
            size
            isStatic
          }
        }
      }
    }
  }
`);

export const SITE_MONEY_STATS = graphql(`
  query SiteMoneyStats($days: Int) {
    siteMoneyStats(days: $days) {
      rangeDays
      from
      to
      days {
        day
        orders
        subscriptionPayments
        subscribers
        subsNew
        subsRenewed
        subsEnded
        trialsStarted
        trialsConverted
        gifts
        revenue {
          currency
          cents
        }
      }
      previousDays {
        day
        orders
        subscriptionPayments
        subscribers
        subsNew
        subsRenewed
        subsEnded
        trialsStarted
        trialsConverted
        gifts
        revenue {
          currency
          cents
        }
      }
    }
  }
`);

// The extra statistics (stats.view): funnel, search, review, developers, load, platforms and
// cosmetics. Counted in memory by the API and written about every minute, or read hourly.
export const INSIGHT_DAY_FIELDS = graphql(`
  fragment InsightDayFields on InsightDay {
    day
    cohortSize
    cohortLinked
    cohortEmoted
    cohortBack7
    cohortBack30
    queuePending
    reviewMedianMinutes
    reviewP90Minutes
    uploadsFailed
    apiKeys
    apiKeysUsed
    appSignIns
    webhookDeliveries
    webhookFailures
    rateLimited
    wsPeak
    wsAverage
    requests
    serverErrors
    latencyP95Ms
    searches
    searchesEmpty
    channelsTwitch
    channelsKick
    activeChannelsTwitch
    activeChannelsKick
    channelsNewTwitch
    channelsNewKick
  }
`);

export const SITE_INSIGHTS = graphql(`
  query SiteInsights($days: Int) {
    siteInsights(days: $days) {
      rangeDays
      from
      to
      since
      returnsSince
      days {
        ...InsightDayFields
      }
      previousDays {
        ...InsightDayFields
      }
      zeroSearches {
        query
        count
      }
      badges {
        id
        name
        shown
        owned
      }
      paints {
        id
        name
        shown
        owned
      }
    }
  }
`);
