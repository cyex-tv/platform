//! Emote slot settings (ADR 0103), in the API's shapes. Re-exported from `model`.

use serde::{Deserialize, Serialize};

use crate::model::AccountSummary;

/// How many emotes a channel set may hold: what everyone starts with, and what subscribed time
/// adds (ADR 0057). Staff with `slots.manage` change them.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
pub struct EmoteSlotSettings {
    /// Slots every account's channel sets have.
    pub base: i32,
    /// What subscribing adds at once, and every subscribed month after it.
    pub step: i32,
    /// The most subscribed time unlocks.
    pub max: i32,
    /// When they were last saved (the migration's time until someone saves). Null for the defaults.
    pub updated_at: Option<String>,
    /// Who saved them last. Only for callers with `slots.view` or `slots.manage`; null otherwise.
    pub updated_by: Option<AccountSummary>,
}

/// What `setEmoteSlotSettings` saves and `emoteSlotPreview` counts: every number at once.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::InputObject))]
#[cfg_attr(feature = "graphql", graphql(name = "EmoteSlotSettingsInput"))]
pub struct EmoteSlotSettingsInput {
    /// 100 to 10000.
    pub base: i32,
    /// 1 to 1000.
    pub step: i32,
    /// `base` to 10000.
    pub max: i32,
}

/// What saving other emote slot settings would do. Slots only ever go up.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
pub struct EmoteSlotPreview {
    /// Accounts that would get more slots.
    pub accounts: i32,
    /// Their channel sets that would move up with them.
    pub sets: i32,
    /// Their channel sets that keep a number set by hand.
    pub kept: i32,
}

/// The settings after a change, and what it raised.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
pub struct EmoteSlotChange {
    pub settings: EmoteSlotSettings,
    /// Accounts that got more slots; null while it is still running.
    pub accounts: Option<i32>,
    /// Channel sets that moved up; null while it is still running.
    pub sets: Option<i32>,
}
