//! Upload standing settings (ADR 0070), in the API's shapes. Re-exported from `model`.

use serde::{Deserialize, Serialize};

use crate::model::AccountSummary;

/// The numbers of uploader standing (ADR 0041) everyone is held to. Staff with
/// `standing.settings` tune them; the defaults are `standingSettingsDefaults`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
pub struct StandingSettings {
    /// Points from which new uploads get their public listing approved on upload.
    pub threshold: i32,
    /// The lowest points go.
    pub floor: i32,
    /// Decay alone never takes points below this; penalties still go down to `floor`.
    pub decay_floor: i32,
    /// What a public listing denied, or an emote unlisted, by staff takes.
    pub denied_penalty: i32,
    /// What an emote deleted or taken down by staff takes.
    pub removed_penalty: i32,
    /// What every `decayDays` without an upload or import take.
    pub decay_points: i32,
    pub decay_days: i32,
    /// Imports earn nothing (ADR 0041, amendment 5): always 0.
    #[cfg_attr(
        feature = "graphql",
        graphql(deprecation = "Imported emotes don't add points; always 0.")
    )]
    pub imported_points: i32,
    /// What an approval adds while the streak is 1 to `step1UpTo`.
    pub step1_points: i32,
    pub step1_up_to: i32,
    /// What an approval adds while the streak is above `step1UpTo` and up to `step2UpTo`.
    pub step2_points: i32,
    pub step2_up_to: i32,
    /// What an approval adds while the streak is above `step2UpTo`.
    pub step3_points: i32,
    /// The least points that may suggest seasonal links.
    pub seasonal_min_points: i32,
    /// When they were last saved (the migration's time until someone saves). Null for the defaults.
    pub updated_at: Option<String>,
    /// Who saved them last. Only for callers with `standing.settings`; null otherwise.
    pub updated_by: Option<AccountSummary>,
}

/// What `setStandingSettings` saves: every number at once.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::InputObject))]
#[cfg_attr(feature = "graphql", graphql(name = "StandingSettingsInput"))]
pub struct StandingSettingsInput {
    /// 1 to 10000.
    pub threshold: i32,
    /// -1000 to 0.
    pub floor: i32,
    /// From `floor` to below `threshold`.
    pub decay_floor: i32,
    /// 0 to 1000.
    pub denied_penalty: i32,
    /// `deniedPenalty` to 1000.
    pub removed_penalty: i32,
    /// 0 to 1000.
    pub decay_points: i32,
    /// 1 to 365.
    pub decay_days: i32,
    /// Ignored: imports earn nothing (ADR 0041, amendment 5).
    #[serde(default)]
    #[cfg_attr(
        feature = "graphql",
        graphql(
            default,
            deprecation = "Imported emotes don't add points. Leave it out; it is ignored."
        )
    )]
    pub imported_points: i32,
    /// 0 to 100.
    pub step1_points: i32,
    /// 1 to 9999.
    pub step1_up_to: i32,
    /// 0 to 100.
    pub step2_points: i32,
    /// Above `step1UpTo`, up to 10000.
    pub step2_up_to: i32,
    /// 0 to 100.
    pub step3_points: i32,
    /// From `floor` to `threshold`.
    pub seasonal_min_points: i32,
}
