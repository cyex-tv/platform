//! Events and their event sets (ADR 0044), and switchable global sets (ADR 0045): the public API
//! types.

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::cosmetics::{Badge, CosmeticImage, Paint, PublicGiftGoal};
use crate::model::{AccountSummary, EmoteSet, Platform};

/// Where an event is in its life. Drafts are for staff only; live and ended events have a
/// public page. Holders keep their event set whatever the state.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, ToSchema)]
#[cfg_attr(feature = "graphql", derive(async_graphql::Enum))]
#[serde(rename_all = "lowercase")]
pub enum EventState {
    Draft,
    Live,
    Ended,
}

impl EventState {
    pub const ALL: [Self; 3] = [Self::Draft, Self::Live, Self::Ended];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Draft => "draft",
            Self::Live => "live",
            Self::Ended => "ended",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|s| s.as_str() == raw)
    }
}

/// How an account came to hold an event set.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, ToSchema)]
#[cfg_attr(feature = "graphql", derive(async_graphql::Enum))]
#[serde(rename_all = "lowercase")]
pub enum EventSetSource {
    /// Staff gave it to the account (`grantEventSet`).
    Grant,
    /// Staff gave it with a list of logins or IDs (`grantEventSetList`).
    List,
    /// A redeemed code.
    Code,
    /// The account claimed it during the event's claim window.
    Claim,
}

impl EventSetSource {
    pub const ALL: [Self; 4] = [Self::Grant, Self::List, Self::Code, Self::Claim];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Grant => "grant",
            Self::List => "list",
            Self::Code => "code",
            Self::Claim => "claim",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|s| s.as_str() == raw)
    }
}

/// An event: a staff campaign that gives one event set, and optionally badges and paints.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, ToSchema)]
#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
pub struct EmoteEvent {
    pub id: String,
    /// The event page is `/events/<slug>`.
    pub slug: String,
    pub title: String,
    pub description: String,
    /// A wide picture for the event page (a cosmetic image staff uploaded).
    pub banner: Option<CosmeticImage>,
    pub state: EventState,
    /// When Claim opens; empty: from when the event is live.
    pub claim_from: Option<String>,
    /// When Claim closes; empty: no claim window unless `claimFrom` is set (then open-ended).
    pub claim_until: Option<String>,
    /// Only accounts holding this role may claim. Empty: anyone signed in.
    pub claim_role_id: Option<String>,
    pub claim_role_name: Option<String>,
    /// Claim is possible now: the event is live and the window is open.
    pub claim_open: bool,
    /// The event set everyone who earns the event holds. Staff edit it with the set mutations.
    pub set: EmoteSet,
    pub badges: Vec<Badge>,
    pub paints: Vec<Paint>,
    /// How many accounts hold the set. Never who.
    pub holder_count: u64,
    /// What gifting subscriptions during the event unlocks (ADR 0053), by months needed. No
    /// counts and no names.
    pub gift_goals: Vec<PublicGiftGoal>,
    /// The signed-in caller holds the set; empty when signed out.
    pub held: Option<bool>,
    pub created_at: String,
    pub updated_at: String,
}

/// An event, briefly: what a holder's set card and a code's answer name.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
pub struct EventSummary {
    pub id: String,
    pub slug: String,
    pub title: String,
    pub state: EventState,
}

/// An event set an account holds, as its profile shows it (`eventSets` on `user`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
pub struct EarnedEventSet {
    pub event: EventSummary,
    pub set: EmoteSet,
    pub source: EventSetSource,
    pub earned_at: String,
}

/// `createEvent`. The event starts as a draft with an empty event set.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::InputObject))]
pub struct CreateEvent {
    /// 1 to 64 characters.
    pub title: String,
    /// 1 to 48 lowercase letters, digits and dashes, not starting or ending with a dash.
    pub slug: String,
    /// Up to 1.000 characters.
    pub description: Option<String>,
    pub banner_image_id: Option<String>,
    /// RFC 3339.
    pub claim_from: Option<String>,
    /// RFC 3339, after `claimFrom`.
    pub claim_until: Option<String>,
    pub claim_role_id: Option<String>,
    /// The event set's slots, 1 to 100 (default 20).
    pub capacity: Option<u32>,
    #[cfg_attr(feature = "graphql", graphql(default))]
    #[serde(default)]
    pub badge_ids: Vec<String>,
    #[cfg_attr(feature = "graphql", graphql(default))]
    #[serde(default)]
    pub paint_ids: Vec<String>,
}

/// `updateEvent`. What is left out stays; an empty string clears an optional field.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::InputObject))]
pub struct UpdateEvent {
    pub title: Option<String>,
    pub slug: Option<String>,
    pub description: Option<String>,
    pub banner_image_id: Option<String>,
    pub claim_from: Option<String>,
    pub claim_until: Option<String>,
    pub claim_role_id: Option<String>,
    /// `LIVE` publishes a draft; `ENDED` ends it (holders keep their set). Never back to draft.
    pub state: Option<EventState>,
    /// The whole new list, when given.
    pub badge_ids: Option<Vec<String>>,
    pub paint_ids: Option<Vec<String>>,
}

/// One holder of an event set, as staff see it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
pub struct EventHolder {
    pub account: AccountSummary,
    pub source: EventSetSource,
    pub reason: Option<String>,
    pub granted_by: Option<AccountSummary>,
    pub granted_at: String,
    /// The event's badges this account still holds because of the event: each can be taken
    /// back on its own (`revokeCosmetic`), or with everything (`revokeEventEverything`).
    #[serde(default)]
    pub badge_ids: Vec<String>,
    /// The event's paints this account still holds because of the event.
    #[serde(default)]
    pub paint_ids: Vec<String>,
}

/// What `revokeEventEverything` took back from one account.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
pub struct EventRevokeOutcome {
    /// The event set was taken back (false: the account didn't hold it).
    pub set: bool,
    pub badge_ids: Vec<String>,
    pub paint_ids: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
pub struct EventHolderPage {
    pub items: Vec<EventHolder>,
    pub total: u64,
}

/// What a list grant did, each login or ID as it was given.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
pub struct EventGrantOutcome {
    /// Now hold the set.
    pub granted: Vec<String>,
    /// Held it already.
    pub already: Vec<String>,
    /// No cyex.tv account for it on that platform, or a login the platform couldn't confirm: try
    /// those again in a few minutes.
    pub not_found: Vec<String>,
    /// Your own account: only the owner gives something to themselves.
    #[serde(default)]
    pub refused: Vec<String>,
}

/// `grantEventSetList`: the platform the logins or IDs are on.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::InputObject))]
pub struct EventListGrant {
    pub platform: Platform,
    /// Up to 1.000 logins or numeric platform user IDs.
    pub users: Vec<String>,
    pub reason: Option<String>,
}

// Switchable global sets (ADR 0045)

/// A switch to another global set at a set time, and optionally back.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
pub struct GlobalSetSchedule {
    /// The set that becomes active at `startsAt`.
    pub set_id: String,
    pub starts_at: String,
    /// When the set active before (`revertSetId`) comes back; empty: it stays.
    pub ends_at: Option<String>,
    pub revert_set_id: Option<String>,
}

/// Every global set, which is active, and what is scheduled.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
pub struct GlobalSets {
    /// Oldest first.
    pub sets: Vec<GlobalSetEntry>,
    pub active_id: String,
    pub schedule: Option<GlobalSetSchedule>,
    /// The automatic return while a timed global set is live.
    pub return_set_id: Option<String>,
    pub return_at: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
pub struct GlobalSetEntry {
    pub id: String,
    pub name: String,
    pub emote_count: u32,
    pub capacity: u32,
    pub active: bool,
    pub created_at: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn states_and_sources_round_trip() {
        for s in EventState::ALL {
            assert_eq!(EventState::parse(s.as_str()), Some(s));
            assert_eq!(
                serde_json::to_string(&s).unwrap(),
                format!("\"{}\"", s.as_str())
            );
        }
        for s in EventSetSource::ALL {
            assert_eq!(EventSetSource::parse(s.as_str()), Some(s));
            assert_eq!(
                serde_json::to_string(&s).unwrap(),
                format!("\"{}\"", s.as_str())
            );
        }
        assert_eq!(EventState::parse("LIVE"), None);
    }
}
