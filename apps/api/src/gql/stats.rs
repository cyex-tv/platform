//! GraphQL: site statistics (ADR 0072).

use async_graphql::{Context, Object, Result};
use cyex_tv_shared::model::{MoneyStats, SiteStats};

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
    /// and subscription payments, as taken per currency, tax included. Needs `stats.view` and
    /// `shop.orders`.
    async fn site_money_stats(&self, ctx: &Context<'_>, days: Option<u32>) -> Result<MoneyStats> {
        let caller = caller(ctx)?;
        stats::money_stats(state(ctx), caller, days)
            .await
            .map_err(api_error)
    }
}
