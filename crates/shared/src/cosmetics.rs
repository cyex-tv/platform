//! Chat cosmetics (ADR 0015): badges and name paints, in the API's shapes. Re-exported from
//! `model`. Separate from cyex deck badges, which are in `deck_badges` (ADR 0101).

use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};

use crate::model::{AccountSummary, EmoteFile, Platform};

/// A badge or a paint.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, ToSchema)]
#[cfg_attr(feature = "graphql", derive(async_graphql::Enum))]
#[serde(rename_all = "lowercase")]
pub enum CosmeticKind {
    Badge,
    Paint,
}

impl CosmeticKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Badge => "badge",
            Self::Paint => "paint",
        }
    }

    /// `None` for anything else.
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "badge" => Some(Self::Badge),
            "paint" => Some(Self::Paint),
            _ => None,
        }
    }
}

/// How a paint is drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, ToSchema)]
#[cfg_attr(feature = "graphql", derive(async_graphql::Enum))]
#[serde(rename_all = "snake_case")]
pub enum PaintKind {
    /// `linear-gradient(<angle>deg, <stops>)`.
    LinearGradient,
    /// `radial-gradient(<shape>, <stops>)`.
    RadialGradient,
    /// The paint's image, drawn into the name's text.
    Image,
}

impl PaintKind {
    pub const ALL: [Self; 3] = [Self::LinearGradient, Self::RadialGradient, Self::Image];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::LinearGradient => "linear_gradient",
            Self::RadialGradient => "radial_gradient",
            Self::Image => "image",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|k| k.as_str() == s)
    }
}

/// The shape of a radial paint.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize, ToSchema)]
#[cfg_attr(feature = "graphql", derive(async_graphql::Enum))]
#[serde(rename_all = "lowercase")]
pub enum PaintShape {
    #[default]
    Circle,
    Ellipse,
}

impl PaintShape {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Circle => "circle",
            Self::Ellipse => "ellipse",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "circle" => Some(Self::Circle),
            "ellipse" => Some(Self::Ellipse),
            _ => None,
        }
    }
}

/// One colour stop of a gradient paint.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, ToSchema)]
#[cfg_attr(
    feature = "graphql",
    derive(async_graphql::SimpleObject, async_graphql::InputObject)
)]
#[cfg_attr(feature = "graphql", graphql(input_name = "PaintStopInput"))]
pub struct PaintStop {
    /// Where along the gradient, 0 to 1. Each stop is at or after the one before.
    pub at: f64,
    /// `#RRGGBB` or `#RRGGBBAA`.
    pub color: String,
}

/// A drop shadow under a painted name (CSS `drop-shadow(x y radius color)`, in px).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, ToSchema)]
#[cfg_attr(
    feature = "graphql",
    derive(async_graphql::SimpleObject, async_graphql::InputObject)
)]
#[cfg_attr(feature = "graphql", graphql(input_name = "PaintShadowInput"))]
pub struct PaintShadow {
    /// −16 to 16.
    pub x: f64,
    /// −16 to 16.
    pub y: f64,
    /// Blur radius, 0 to 16.
    pub radius: f64,
    /// `#RRGGBB` or `#RRGGBBAA`.
    pub color: String,
}

/// A badge's or an image paint's picture, served at `{host}/{name}` like emote files.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
pub struct CosmeticImage {
    pub id: String,
    pub kind: CosmeticKind,
    /// For example `https://cdn.cyex.tv/cosmetics/badges/<sha256>`.
    pub host: String,
    /// WebP and AVIF at 1x, 2x and 4x, and static first frames for animations. Empty until the
    /// worker made them. A badge also has the size ladder (`128`, `256`, `512`) and `original`:
    /// the picture at its real size (at most 512 px; a bigger upload is scaled down to 512),
    /// with the real `width` and `height` in its entry.
    pub files: Vec<EmoteFile>,
    pub animated: bool,
    /// The original's size in px.
    pub width: u32,
    pub height: u32,
    /// The files are made: only then can a badge or paint use it.
    pub ready: bool,
    pub created_at: String,
}

/// A chat badge, shown before a chatter's name.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
pub struct Badge {
    pub id: String,
    pub name: String,
    pub tooltip: String,
    /// Square, 18 px at 1x.
    pub image: CosmeticImage,
    pub created_at: String,
    pub updated_at: String,
    /// Only a subscriber can show it (ADR 0047). Anyone may own it; an account that isn't a
    /// subscriber can't pick it, and one whose subscription ran out shows none instead.
    #[serde(default)]
    #[schema(required = false)]
    pub requires_subscription: bool,
}

/// What the cyex.tv website calls a badge on its own pages (ADR 0109). This is NOT the badge's name:
/// don't show it in a third-party app. The right one is `Badge.name`, with `Badge.tooltip` on hover.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
pub struct BadgeSiteName {
    /// The badge's catalog ID (`Badge.id`).
    pub badge_id: String,
    /// The website's own label. Not the badge's name: use `Badge.name` in your app.
    pub site_name: String,
}

/// A name paint: a gradient or a picture drawn into the chatter's name.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, ToSchema)]
#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
pub struct Paint {
    pub id: String,
    pub name: String,
    pub kind: PaintKind,
    /// Degrees, 0 to 360, CSS convention (0 points up, 90 to the right). Linear only.
    pub angle: u16,
    /// `repeating-*-gradient`, or a tiled image.
    pub repeat: bool,
    /// Radial only.
    pub shape: PaintShape,
    /// Shown where a client can't draw the paint.
    pub color: Option<String>,
    /// 2 to 10 for gradients; none for image paints.
    pub stops: Vec<PaintStop>,
    /// At most 4.
    pub shadows: Vec<PaintShadow>,
    /// Image paints only. 64 px tall at 1x.
    pub image: Option<CosmeticImage>,
    pub created_at: String,
    pub updated_at: String,
    /// Only a subscriber can show it (ADR 0047). Anyone may own it; an account that isn't a
    /// subscriber can't pick it, and one whose subscription ran out shows none instead.
    #[serde(default)]
    #[schema(required = false)]
    pub requires_subscription: bool,
}

/// A font a subscriber's username can show in (ADR 0094). The file has `A-Z a-z 0-9 _` only, in
/// one weight and already sized to match ordinary text: show a name with any other character in
/// your own font as a whole. Load it the first time someone in view shows it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
pub struct NameFont {
    pub id: String,
    pub name: String,
    /// The WOFF2 file. It never changes under one address: cache it for good.
    pub url: String,
    /// The font's licence text.
    pub license_url: String,
}

/// Every badge, paint and name font, for clients to cache (`GET /v1/cosmetics`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, ToSchema)]
#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
pub struct CosmeticCatalog {
    pub badges: Vec<Badge>,
    pub paints: Vec<Paint>,
    /// The fonts subscribers can show their username in (ADR 0094).
    #[serde(default)]
    #[schema(required = false)]
    pub fonts: Vec<NameFont>,
}

/// How many accounts own one badge or paint, and how many show it now.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
pub struct CosmeticCount {
    /// The cosmetic's catalog ID.
    pub id: String,
    /// Accounts that own it.
    pub owners: u64,
    /// Accounts that show it in chat now (equipped, and not locked by a lapsed subscription).
    /// It can be more than `owners`: staff with every cosmetic can show one they don't own.
    pub active: u64,
}

/// Owner and active counts for the released catalog (`GET /v1/cosmetics/counts`). Every released
/// badge and paint is listed, with zeros when nobody owns or shows it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
pub struct CosmeticCounts {
    pub badges: Vec<CosmeticCount>,
    pub paints: Vec<CosmeticCount>,
}

/// What one chatter shows, as IDs from the catalog. Only chatters showing something are listed.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
pub struct UserCosmetics {
    pub platform_user_id: String,
    pub badge_id: Option<String>,
    pub paint_id: Option<String>,
    /// The font of the username, one of the catalog's `fonts` (ADR 0094).
    #[serde(default)]
    pub font_id: Option<String>,
}

/// `GET /v1/cosmetics/users`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct UserCosmeticsResult {
    pub users: Vec<UserCosmetics>,
}

/// The query of `GET /v1/cosmetics/users`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct UserCosmeticsQuery {
    /// `twitch` or `kick`.
    pub platform: Platform,
    /// Up to 100 platform user IDs, comma-separated.
    pub ids: String,
}

/// What one account shows, with the badge and paint themselves (its ID, badge and paint).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
pub struct AccountCosmetics {
    pub account_id: String,
    pub badge: Option<Badge>,
    pub paint: Option<Paint>,
    /// The font of its name, one of the catalog's `fonts` (ADR 0094); null for none.
    #[serde(default)]
    pub font_id: Option<String>,
    /// The colour the account's name takes where no paint is shown: the `#rrggbb` of its most
    /// senior public role that has one (as `roleColor` on `user`); null for none (the
    /// default user role has no colour).
    #[serde(default)]
    pub name_color: Option<String>,
}

/// Every badge and paint an account owns, for anyone to see on its profile (owner rule
/// 2026/12/07): what is collected, not how or since when.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
pub struct CosmeticCollection {
    pub account_id: String,
    pub badges: Vec<Badge>,
    pub paints: Vec<Paint>,
}

/// An account's cosmetics: what it owns and what it shows.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
pub struct OwnedCosmetics {
    pub account: AccountSummary,
    pub badges: Vec<Badge>,
    pub paints: Vec<Paint>,
    /// The badge shown, one of `badges`.
    pub badge_id: Option<String>,
    /// The paint shown, one of `paints`.
    pub paint_id: Option<String>,
    /// The name font shown, one of the catalog's `fonts` (ADR 0094). Null for none and without a
    /// subscription; the pick is kept and shows again with the next one.
    #[serde(default)]
    pub font_id: Option<String>,
    /// The account can pick a name font now: it counts as a subscriber, or has all cosmetics.
    #[serde(default)]
    pub can_use_fonts: bool,
    /// The account counts as a subscriber now (a running subscription or a subscriber role,
    /// ADR 0047): it can show subscriber-only cosmetics. Without it, a subscriber-only pick
    /// shows as none (`badgeId`/`paintId` are null).
    #[serde(default)]
    pub subscribed: bool,
    /// When its subscription periods run out (RFC 3339); null without one (a subscriber role
    /// doesn't end).
    #[serde(default)]
    pub subscription_ends_at: Option<String>,
    /// Owned badges that can't be shown or picked now (ADR 0050): subscriber-only ones without
    /// a subscription, and ones held through a subscriber reward without a running subscription.
    /// Listed greyed out: "Needs a running subscription".
    #[serde(default)]
    pub locked_badge_ids: Vec<String>,
    /// Owned paints that can't be shown or picked now (as `lockedBadgeIds`).
    #[serde(default)]
    pub locked_paint_ids: Vec<String>,
    /// Owned badges held through a subscriber reward (ADR 0050), locked or not.
    #[serde(default)]
    pub reward_badge_ids: Vec<String>,
    /// Owned paints held through a subscriber reward (ADR 0050), locked or not.
    #[serde(default)]
    pub reward_paint_ids: Vec<String>,
}

/// How an account came to own a cosmetic: given by staff, bought in the shop (ADR 0016), from an
/// event, or from a redeem code.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::Enum))]
#[serde(rename_all = "lowercase")]
pub enum EntitlementSource {
    Grant,
    Purchase,
    Event,
    Code,
    /// A subscriber reward (ADR 0050): kept forever, locked while the account has no running
    /// subscription.
    Subscriber,
}

impl EntitlementSource {
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "grant" => Some(Self::Grant),
            "purchase" => Some(Self::Purchase),
            "event" => Some(Self::Event),
            "code" => Some(Self::Code),
            "subscriber" => Some(Self::Subscriber),
            // A gift goal is an event reward: shown as an event source.
            "gift_goal" => Some(Self::Event),
            _ => None,
        }
    }
}

/// One account owning one cosmetic.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
pub struct Entitlement {
    pub account: AccountSummary,
    pub kind: CosmeticKind,
    pub cosmetic_id: String,
    pub source: EntitlementSource,
    pub reason: Option<String>,
    pub granted_by: Option<AccountSummary>,
    pub granted_at: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
pub struct EntitlementPage {
    pub items: Vec<Entitlement>,
    pub total: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::InputObject))]
#[cfg_attr(feature = "graphql", graphql(name = "CreateBadgeInput"))]
pub struct CreateBadge {
    /// 1 to 32 characters, unique.
    pub name: String,
    /// Up to 64 characters. Left out or empty: the badge's name.
    #[serde(default)]
    pub tooltip: Option<String>,
    /// A ready badge image from `POST /v1/cosmetics/images`.
    pub image_id: String,
    /// Only a subscriber can show it (ADR 0047). Default false.
    #[serde(default)]
    pub requires_subscription: Option<bool>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::InputObject))]
#[cfg_attr(feature = "graphql", graphql(name = "UpdateBadgeInput"))]
pub struct UpdateBadge {
    pub name: Option<String>,
    pub tooltip: Option<String>,
    /// Another ready badge image.
    pub image_id: Option<String>,
    /// Only a subscriber can show it (ADR 0047). Default false; left out: unchanged.
    #[serde(default)]
    pub requires_subscription: Option<bool>,
}

/// A whole paint: `createPaint` makes one, `updatePaint` replaces every field.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::InputObject))]
#[cfg_attr(feature = "graphql", graphql(name = "PaintInput"))]
pub struct PaintInput {
    /// 1 to 32 characters, unique.
    pub name: String,
    pub kind: PaintKind,
    /// 0 to 360, default 90.
    pub angle: Option<u16>,
    /// Default false.
    pub repeat: Option<bool>,
    /// Default `CIRCLE`.
    pub shape: Option<PaintShape>,
    /// `#RRGGBB` or `#RRGGBBAA`.
    pub color: Option<String>,
    /// 2 to 10 for gradients, none for `IMAGE`.
    #[serde(default)]
    #[cfg_attr(feature = "graphql", graphql(default))]
    pub stops: Vec<PaintStop>,
    /// At most 4.
    #[serde(default)]
    #[cfg_attr(feature = "graphql", graphql(default))]
    pub shadows: Vec<PaintShadow>,
    /// A ready paint image; `IMAGE` paints only.
    pub image_id: Option<String>,
    /// Only a subscriber can show it (ADR 0047). Default false when made; left out on `updatePaint`: unchanged.
    #[serde(default)]
    pub requires_subscription: Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::InputObject))]
#[cfg_attr(feature = "graphql", graphql(name = "GrantCosmeticInput"))]
pub struct GrantCosmetic {
    pub account_id: String,
    pub kind: CosmeticKind,
    pub cosmetic_id: String,
    /// Why, for the audit log. Optional; up to 500 characters. Blank counts as none.
    #[serde(default)]
    pub reason: Option<String>,
}

/// Multipart upload (REST only): a badge or paint picture.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct UploadCosmeticImage {
    /// `badge` or `paint`.
    pub kind: String,
    #[schema(value_type = String, format = Binary)]
    pub file: Vec<u8>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_round_trip() {
        for k in [CosmeticKind::Badge, CosmeticKind::Paint] {
            assert_eq!(CosmeticKind::parse(k.as_str()), Some(k));
            assert_eq!(
                serde_json::to_string(&k).unwrap(),
                format!("\"{}\"", k.as_str())
            );
        }
        for k in PaintKind::ALL {
            assert_eq!(PaintKind::parse(k.as_str()), Some(k));
            assert_eq!(
                serde_json::to_string(&k).unwrap(),
                format!("\"{}\"", k.as_str())
            );
        }
        for s in [PaintShape::Circle, PaintShape::Ellipse] {
            assert_eq!(PaintShape::parse(s.as_str()), Some(s));
        }
        assert_eq!(
            EntitlementSource::parse("grant"),
            Some(EntitlementSource::Grant)
        );
        assert_eq!(CosmeticKind::parse("Badge"), None);
        assert_eq!(PaintKind::parse("url"), None);
    }
}

// Subscriber rewards (ADR 0050)

/// Where a subscriber reward stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::Enum))]
#[serde(rename_all = "lowercase")]
pub enum SubscriberRewardState {
    /// Not launched and no launch time: gives nothing.
    Draft,
    /// Launches by itself at the first run after `launchAt`.
    Scheduled,
    /// Launched: every run gives it to whoever qualifies.
    Live,
    /// Its end (`endsAt`) has passed: it gives nothing more; what it gave is kept (ADR 0056).
    Ended,
}

/// One badge or paint in a reward.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
pub struct SubscriberRewardItem {
    pub kind: CosmeticKind,
    pub id: String,
    pub name: String,
    /// The badge, for its picture (`kind` badge).
    pub badge: Option<Badge>,
    /// The paint, for its swatch (`kind` paint).
    pub paint: Option<Paint>,
    /// Kept out of "This month's cosmetics" on the subscription hub (a founder badge, say). The
    /// reward still gives it. Lists on the hub never carry hidden items.
    #[serde(default)]
    pub hidden_in_hub: bool,
}

/// A bundle of badges and paints given to subscribers with at least `minMonths` of subscribed
/// time (a month is 30 days in total, not in a row). One per month step.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
pub struct SubscriberReward {
    pub id: String,
    /// 0: every subscriber.
    pub min_months: u32,
    /// Staff's own note.
    pub note: Option<String>,
    pub state: SubscriberRewardState,
    /// When it launches by itself (RFC 3339); null without a time.
    pub launch_at: Option<String>,
    /// When it was launched; null until then.
    pub launched_at: Option<String>,
    /// When it stops giving (RFC 3339, ADR 0056); null: no end.
    #[serde(default)]
    pub ends_at: Option<String>,
    pub items: Vec<SubscriberRewardItem>,
    /// Accounts it gave at least one cosmetic to.
    pub holders: u32,
    /// Accounts that qualify now and still miss one of its cosmetics.
    pub waiting: u32,
    pub created_at: String,
    pub updated_at: String,
}

/// What started a run.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::Enum))]
#[serde(rename_all = "lowercase")]
pub enum SubscriberRunTrigger {
    /// The 01:00 or 13:00 Europe/Berlin run.
    Schedule,
    /// Staff's "Run now".
    Manual,
    /// Staff's "Push now" of one reward.
    Push,
    /// One reward, the moment it launched (ADR 0114).
    Launch,
}

/// Where a run stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::Enum))]
#[serde(rename_all = "lowercase")]
pub enum SubscriberRunState {
    Queued,
    Running,
    Done,
    Failed,
}

/// One pass that gives subscriber rewards.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
pub struct SubscriberRewardRun {
    pub id: String,
    pub trigger: SubscriberRunTrigger,
    pub state: SubscriberRunState,
    /// The reward pushed or launched (`PUSH`, `LAUNCH`).
    pub reward_id: Option<String>,
    /// Who started it; null for the schedule and a launch.
    pub requested_by: Option<AccountSummary>,
    /// Scheduled rewards it launched.
    pub launched: u32,
    /// Cosmetics it gave.
    pub given: u32,
    /// Accounts it gave something to.
    pub accounts: u32,
    pub error: Option<String>,
    pub created_at: String,
    pub started_at: Option<String>,
    pub finished_at: Option<String>,
}

/// The Subscribers admin page in one read.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
pub struct SubscriberRewardBoard {
    /// By `minMonths`, every subscriber first.
    pub rewards: Vec<SubscriberReward>,
    /// Accounts with a running subscription now.
    pub subscribers: u32,
    /// Accounts that qualify for a launched reward and still miss something of it.
    pub waiting: u32,
    /// The next scheduled run (01:00 or 13:00 Europe/Berlin), RFC 3339.
    pub next_run_at: String,
    /// A run queued or running now; "Run now" and "Push now" wait for it.
    pub open_run: Option<SubscriberRewardRun>,
    /// The last 10 runs, newest first.
    pub runs: Vec<SubscriberRewardRun>,
}

/// A badge or paint to put in a reward.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::InputObject))]
#[cfg_attr(feature = "graphql", graphql(name = "SubscriberRewardItemInput"))]
pub struct SubscriberRewardItemRef {
    pub kind: CosmeticKind,
    pub id: String,
}

/// When a reward launches.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::Enum))]
#[serde(rename_all = "lowercase")]
pub enum SubscriberRewardLaunch {
    /// Keep as draft (a launched reward can't go back: `reward_launched`).
    Draft,
    /// Launch now: given within seconds.
    Now,
    /// Launch at `launchAt`.
    At,
}

/// When a reward stops giving (ADR 0056).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::Enum))]
#[serde(rename_all = "lowercase")]
pub enum SubscriberRewardEnd {
    /// No end.
    None,
    /// At `endsAt`.
    At,
    /// Now.
    Now,
}

/// A reward to create or change.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::InputObject))]
#[cfg_attr(feature = "graphql", graphql(name = "SubscriberRewardInput"))]
pub struct SubscriberRewardInput {
    /// 0 to 1200; 0 is every subscriber. One reward per step (`months_taken`).
    pub min_months: u32,
    /// Up to 200 characters; blank is none.
    #[serde(default)]
    pub note: Option<String>,
    /// Up to 20 badges and paints, each in no other reward (`cosmetic_in_reward`).
    pub items: Vec<SubscriberRewardItemRef>,
    /// Left out on a change: unchanged. On create: draft.
    #[serde(default)]
    pub launch: Option<SubscriberRewardLaunch>,
    /// With `launch: AT`: when (RFC 3339, in the future).
    #[serde(default)]
    pub launch_at: Option<String>,
    /// When it stops giving (ADR 0056). Left out on a change: unchanged. On create: no end.
    #[serde(default)]
    pub end: Option<SubscriberRewardEnd>,
    /// With `end: AT`: when (RFC 3339, in the future and after the start).
    #[serde(default)]
    pub ends_at: Option<String>,
    /// On create: a running step this one replaces. Its end is set to this step's start, so
    /// one set follows the other without a gap or an overlap.
    #[serde(default)]
    pub replaces_id: Option<String>,
}

/// What a reward would give now.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
pub struct SubscriberRewardPreview {
    /// Accounts that qualify now and miss at least one of the cosmetics.
    pub accounts: u32,
    /// Cosmetics that would be given.
    pub cosmetics: u32,
}

/// The signed-in account's subscribed time and the launched steps (ADR 0050). Drafts and
/// scheduled steps never show.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
pub struct SubscriberProgress {
    /// A running subscription now.
    pub subscribed: bool,
    /// Whole months of subscribed time so far (30 days each, in total).
    pub months: u32,
    /// The launched steps, in months, ascending.
    pub steps: Vec<u32>,
    /// The next launched step above `months`; null when none is left.
    pub next_step: Option<u32>,
    /// Whole days of subscribed time so far, gifted time included (ADR 0053).
    #[serde(default)]
    pub total_days: u32,
    /// This month's cosmetics while subscribed: the every-subscriber reward's and the highest
    /// step reached's (launched ones only). Empty when not subscribed.
    #[serde(default)]
    pub current_cosmetics: Vec<SubscriberRewardItem>,
    /// The highest launched step at or below `months`; null below the first step.
    #[serde(default)]
    pub reached_step: Option<u32>,
    /// The cosmetics of `reachedStep`, items kept out of the hub left out.
    #[serde(default)]
    pub reached_cosmetics: Vec<SubscriberRewardItem>,
    /// The cosmetics of `nextStep`, items kept out of the hub left out.
    #[serde(default)]
    pub next_cosmetics: Vec<SubscriberRewardItem>,
    /// When the subscribed time reaches `nextStep` if the running period goes on (RFC 3339); null
    /// without a running period or a next step.
    #[serde(default)]
    pub next_step_at: Option<String>,
    /// Cosmetics of `reachedStep` the account doesn't hold yet: the next run gives them.
    #[serde(default)]
    pub reached_pending: u32,
    /// The next scheduled reward run (01:00 or 13:00 Europe/Berlin), RFC 3339.
    #[serde(default)]
    pub next_run_at: String,
    /// Seconds until these lists change by themselves (a step launches or ends): ask again then.
    /// Null when nothing changes within a day.
    #[serde(default)]
    pub changes_in_seconds: Option<u32>,
}

// Event gift goals (ADR 0053)

/// One badge or paint of a gift goal.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, ToSchema)]
#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
pub struct EventGiftGoalItem {
    pub kind: CosmeticKind,
    pub id: String,
    pub name: String,
    /// The badge, for its picture (`kind` badge).
    pub badge: Option<Badge>,
    /// The paint, for its swatch (`kind` paint).
    pub paint: Option<Paint>,
}

/// A gift goal as everyone sees it on the event page: what gifting that many months unlocks.
/// Never how many accounts reached it, and never who.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, ToSchema)]
#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
pub struct PublicGiftGoal {
    /// Months of gifts needed (a year counts 12).
    pub gifts_needed: u32,
    /// Gifts paid from this time (RFC 3339) count.
    pub counts_from: String,
    /// Gifts paid before this time count.
    pub counts_until: String,
    pub cosmetics: Vec<EventGiftGoalItem>,
}

/// A gift goal for staff.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
pub struct EventGiftGoal {
    pub id: String,
    pub event_id: String,
    pub gifts_needed: u32,
    pub counts_from: String,
    pub counts_until: String,
    /// Staff's own note.
    pub note: Option<String>,
    pub items: Vec<EventGiftGoalItem>,
    /// Accounts that hold it now.
    pub reached: u32,
    pub created_at: String,
    pub updated_at: String,
}

/// A badge or paint to put in a gift goal.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::InputObject))]
#[cfg_attr(feature = "graphql", graphql(name = "EventGiftGoalItemInput"))]
pub struct EventGiftGoalItemRef {
    pub kind: CosmeticKind,
    pub id: String,
}

/// What a gift goal is to be.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::InputObject))]
#[cfg_attr(feature = "graphql", graphql(name = "EventGiftGoalInput"))]
pub struct EventGiftGoalInput {
    /// Months of gifts to reach it, 1 to 1000 (a year counts 12).
    pub gifts_needed: u32,
    /// Gifts paid from this time (RFC 3339) count.
    pub counts_from: String,
    /// Gifts paid before this time count; after `countsFrom`.
    pub counts_until: String,
    /// Staff's own note, up to 200 characters.
    pub note: Option<String>,
    /// Up to 20 badges and paints. Each is in one goal only.
    pub items: Vec<EventGiftGoalItemRef>,
}

/// Where the caller stands on one goal.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
pub struct GiftGoalProgress {
    pub goal_id: String,
    pub gifts_needed: u32,
    /// Months you gifted inside this goal's window.
    pub gifts: u32,
    pub reached: bool,
}

/// The caller's own gifting progress in an event.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
pub struct EventGiftProgress {
    pub event_id: String,
    /// The most months you gifted inside any goal's window.
    pub gifts: u32,
    /// By gifts needed.
    pub goals: Vec<GiftGoalProgress>,
}
