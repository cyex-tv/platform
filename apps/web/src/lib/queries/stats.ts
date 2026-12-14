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
        revenue {
          currency
          cents
        }
      }
      previousDays {
        day
        orders
        subscriptionPayments
        revenue {
          currency
          cents
        }
      }
    }
  }
`);
