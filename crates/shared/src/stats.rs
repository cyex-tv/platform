//! Site statistics (ADR 0072), in the API's shapes. Re-exported from `model`.
//!
//! Days are Berlin calendar days, written `2026-12-14`. Numbers about emotes in sets and channels
//! say where emotes are, never how often they are used in chat: cyex.tv does not count that.

use serde::{Deserialize, Serialize};

use crate::model::Emote;

/// One day of the statistics page. Flows (`...New`, adds, uploads) are what happened that day;
/// totals (`...Total`, `emotesLive`, `identities...`) are how many there were at its end (today:
/// now). Totals before the first day the worker counted them are the rows that still exist, by
/// the day they were made.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
pub struct StatDay {
    pub day: String,
    pub accounts_new: u64,
    pub accounts_total: u64,
    /// Connections linked that day, per platform (a new account links its first one).
    pub links_twitch: u64,
    pub links_kick: u64,
    pub links_discord: u64,
    /// Accounts with a connection on each platform.
    pub identities_twitch: u64,
    pub identities_kick: u64,
    pub identities_discord: u64,
    /// Accounts signed in on the website that day.
    pub active_accounts: u64,
    /// Unique website visitors, counted anonymously (no cookies; ADR 0072).
    pub visitors: u64,
    pub emotes_uploaded: u64,
    /// Of `emotesUploaded`, the ones imported from another platform.
    pub emotes_imported: u64,
    /// Review decisions that day.
    pub emotes_approved: u64,
    pub emotes_rejected: u64,
    /// Approved emotes that aren't deleted.
    pub emotes_live: u64,
    /// Emotes put in and taken out of sets.
    pub set_adds: u64,
    pub set_removes: u64,
    /// Emote slots in use across every set.
    pub slots_total: u64,
    /// Channels that added or removed an emote (each channel once per emote and hour).
    pub channel_adds: u64,
    pub channel_removes: u64,
    pub channels_new: u64,
    pub channels_total: u64,
    /// Channel and personal sets made (the global sets are not counted).
    pub sets_new: u64,
    pub sets_total: u64,
    pub reports_new: u64,
}

/// An emote and where it is: the channels showing it and the sets holding it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
pub struct StatEmoteUse {
    pub emote: Emote,
    /// Channels whose active set holds it.
    pub channels: u32,
    /// Sets holding it, active or not.
    pub sets: u32,
}

/// An emote channels added in the range.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
pub struct StatEmoteAdds {
    pub emote: Emote,
    pub channels_added: u32,
    pub channels_removed: u32,
}

/// The statistics page (`siteStats`). Needs `stats.view`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
pub struct SiteStats {
    /// The days asked for; 0 for all of them.
    pub range_days: u32,
    /// The first and last day of `days` (the last is today).
    pub from: String,
    pub to: String,
    /// When today's numbers were last counted; null before the worker's first run.
    pub updated_at: Option<String>,
    /// The first day signed-in accounts and visitors were counted (they have no history before).
    pub active_since: Option<String>,
    pub visitors_since: Option<String>,
    /// Every day of the range, oldest first.
    pub days: Vec<StatDay>,
    /// The same number of days just before, for the change against them; empty for all days.
    pub previous_days: Vec<StatDay>,
    /// The emotes the most channels show now (refreshed about hourly).
    pub top_emotes: Vec<StatEmoteUse>,
    /// The emotes the most channels added in the range.
    pub most_added: Vec<StatEmoteAdds>,
}

/// An amount in the smallest unit of a currency.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
pub struct MoneyAmount {
    /// ISO 4217, upper case.
    pub currency: String,
    pub cents: i64,
}

/// One day of money: shop orders paid (refunded ones included) and subscription payments, as
/// taken, tax included.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
pub struct MoneyDay {
    pub day: String,
    pub orders: u64,
    pub subscription_payments: u64,
    /// Accounts with a running subscription at the end of the day (a stock; only counted from
    /// the first run of the subscription statistics on, then 0).
    pub subscribers: u64,
    /// New paid subscriptions (a first payment that opens a subscription), renewals (later
    /// payments), and accounts whose access ended with nothing after it (ADR 0072).
    pub subs_new: u64,
    pub subs_renewed: u64,
    pub subs_ended: u64,
    /// Free trials started (a code's or a campaign's), and trials whose first paid payment came
    /// that day.
    pub trials_started: u64,
    pub trials_converted: u64,
    /// Subscription gifts paid for that day.
    pub gifts: u64,
    /// Per currency, largest first.
    pub revenue: Vec<MoneyAmount>,
}

/// Money on the statistics page (`siteMoneyStats`). Needs `stats.view`, and `shop.orders` or
/// `stats.money`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
pub struct MoneyStats {
    pub range_days: u32,
    pub from: String,
    pub to: String,
    pub days: Vec<MoneyDay>,
    pub previous_days: Vec<MoneyDay>,
}

/// Upper bounds of the API latency buckets, in milliseconds. A request slower than the last
/// bound is counted in one more bucket after them.
pub const LATENCY_BOUNDS_MS: [u32; 10] = [5, 10, 25, 50, 100, 250, 500, 1000, 2500, 5000];

/// The upper bound, in milliseconds, of the bucket the `q`th share (0 to 1) of the requests falls
/// in: the p95 of `counts` (one count per bound of [`LATENCY_BOUNDS_MS`], then the overflow) is
/// at most this, to within one bucket. Without requests, none; past the last bound it is the
/// last bound.
pub fn percentile_ms(counts: &[u64], q: f64) -> Option<u32> {
    let total: u64 = counts.iter().sum();
    if total == 0 {
        return None;
    }
    // The request at this rank (1-based), rounded up so p100 is the slowest.
    let rank = ((total as f64) * q.clamp(0.0, 1.0)).ceil().max(1.0) as u64;
    let mut seen = 0;
    for (i, n) in counts.iter().enumerate() {
        seen += n;
        if seen >= rank {
            return Some(
                LATENCY_BOUNDS_MS
                    .get(i)
                    .copied()
                    .unwrap_or(LATENCY_BOUNDS_MS[LATENCY_BOUNDS_MS.len() - 1]),
            );
        }
    }
    None
}

/// One day of the extra statistics (ADR 0072, amended 2026/12/22). Cohort numbers are by the day
/// the accounts were made; the rest as in [`StatDay`]: flows are what happened that day, stocks
/// how many there were at its end, `live...` numbers are counted in memory by the API and
/// written about every minute (per API instance for the connection numbers).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
pub struct InsightDay {
    pub day: String,
    /// Accounts made that day, how many have linked a channel, put an emote in a set, and came
    /// back on a later day within 7 and 30 days. Counted for 31 days after the day, then final.
    pub cohort_size: u64,
    pub cohort_linked: u64,
    pub cohort_emoted: u64,
    pub cohort_back7: u64,
    pub cohort_back30: u64,
    /// Emotes waiting for review at the end of the day (a stock).
    pub queue_pending: u64,
    /// Minutes from upload to a person's verdict, median and 90th percentile, of the emotes
    /// reviewed that day (0 when none were).
    pub review_median_minutes: u64,
    pub review_p90_minutes: u64,
    /// Emote uploads whose processing failed for good.
    pub uploads_failed: u64,
    /// Developer API keys made, and used in the 30 days before (stocks).
    pub api_keys: u64,
    pub api_keys_used: u64,
    /// Desktop app sign-ins.
    pub app_sign_ins: u64,
    pub webhook_deliveries: u64,
    pub webhook_failures: u64,
    pub rate_limited: u64,
    /// Open live-update connections: the day's highest and average sample, per API instance.
    pub ws_peak: u64,
    pub ws_average: u64,
    pub requests: u64,
    pub server_errors: u64,
    /// The 95th percentile of the API's answer time, in milliseconds, to within a bucket (0
    /// without requests).
    pub latency_p95_ms: u64,
    /// Emote searches by text (first page), and the ones that found nothing.
    pub searches: u64,
    pub searches_empty: u64,
    /// Channels per platform (stock), the ones that changed their emotes in the 30 days before
    /// (stock), and the ones made that day.
    pub channels_twitch: u64,
    pub channels_kick: u64,
    pub active_channels_twitch: u64,
    pub active_channels_kick: u64,
    pub channels_new_twitch: u64,
    pub channels_new_kick: u64,
}

/// A search text that found no emote, and how often in the range.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
pub struct StatMiss {
    pub query: String,
    pub count: u64,
}

/// A badge or paint, how many accounts show it and how many own it (a stock, about hourly).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
pub struct StatCosmeticUse {
    pub id: String,
    pub name: String,
    pub shown: u32,
    pub owned: u32,
}

/// The extra statistics (`siteInsights`). Needs `stats.view`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
pub struct SiteInsights {
    pub range_days: u32,
    pub from: String,
    pub to: String,
    /// The first day the stocks and counters here were kept (nothing before it).
    pub since: Option<String>,
    /// The first day a return of an account was noticed; cohorts before it have no returns.
    pub returns_since: Option<String>,
    pub days: Vec<InsightDay>,
    pub previous_days: Vec<InsightDay>,
    /// The search texts that found nothing most often in the range (top 20, kept 90 days).
    pub zero_searches: Vec<StatMiss>,
    pub badges: Vec<StatCosmeticUse>,
    pub paints: Vec<StatCosmeticUse>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn p95_is_the_bucket_the_95th_request_falls_in() {
        // 100 requests: 90 within 5 ms, 6 within 50 ms, 4 within 5 s.
        let mut counts = [0_u64; 11];
        counts[0] = 90;
        counts[3] = 6;
        counts[9] = 4;
        assert_eq!(percentile_ms(&counts, 0.95), Some(50));
        assert_eq!(percentile_ms(&counts, 0.5), Some(5));
        assert_eq!(percentile_ms(&counts, 1.0), Some(5000));
    }

    #[test]
    fn p95_needs_requests_and_stops_at_the_last_bound() {
        assert_eq!(percentile_ms(&[0; 11], 0.95), None);
        let mut slow = [0_u64; 11];
        slow[10] = 5;
        assert_eq!(percentile_ms(&slow, 0.95), Some(5000));
    }
}
