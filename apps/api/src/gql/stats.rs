//! GraphQL: site statistics (ADR 0072).

use async_graphql::{Context, Object, Result};
use cyex_tv_shared::model::{MoneyStats, SiteInsights, SiteStats};

use super::{api_error, caller, state};
use crate::stats;

#[derive(Default)]
pub struct StatsQuery;

#[Object]
impl StatsQuery {
    /// The statistics page: every day of the last `days` (default 30, at most 3660; 0 for every
    /// day there is) and as many days before them, with growth, signed-in accounts and visitors
    /// per day, emotes, sets, channels and reports; the emotes the most channels show and the ones
    /// they added most in the range. Days are Berlin calendar days; counts are at most minutes
    /// old, totals about an hour. Never chat usage: cyex.tv doesn't count it. Needs `stats.view`.
    async fn site_stats(&self, ctx: &Context<'_>, days: Option<u32>) -> Result<SiteStats> {
        let caller = caller(ctx)?;
        stats::site_stats(state(ctx), caller, days)
            .await
            .map_err(api_error)
    }

    /// Money per day for the same range as `siteStats`: shop orders paid (refunded ones included)
    /// and subscription payments, as taken per currency, tax included. Needs `stats.view`, and
    /// `shop.orders` or `stats.money`.
    async fn site_money_stats(&self, ctx: &Context<'_>, days: Option<u32>) -> Result<MoneyStats> {
        let caller = caller(ctx)?;
        stats::money_stats(state(ctx), caller, days)
            .await
            .map_err(api_error)
    }

    /// More statistics for the same range as `siteStats`: the new-user funnel by signup day,
    /// emote searches and the ones that found nothing, the review queue, developer keys, hooks and
    /// refusals, the API's load and answer times, Twitch against Kick, and the badges and paints
    /// accounts show most. Counted in memory by the API and written about once a minute, or read
    /// from the database about hourly. Needs `stats.view`.
    async fn site_insights(&self, ctx: &Context<'_>, days: Option<u32>) -> Result<SiteInsights> {
        let caller = caller(ctx)?;
        stats::site_insights(state(ctx), caller, days)
            .await
            .map_err(api_error)
    }
}
