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
    /// Per currency, largest first.
    pub revenue: Vec<MoneyAmount>,
}

/// Money on the statistics page (`siteMoneyStats`). Needs `stats.view` and `shop.orders`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
pub struct MoneyStats {
    pub range_days: u32,
    pub from: String,
    pub to: String,
    pub days: Vec<MoneyDay>,
    pub previous_days: Vec<MoneyDay>,
}
