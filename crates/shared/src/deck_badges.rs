//! cyex deck badges in the API's shapes (ADR 0101). Re-exported from `model`. A kind of badge of
//! their own beside cyex.tv's (`cosmetics`): the fields both have are named and mean the same.

use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};

use crate::model::Platform;

/// The format of a deck badge picture.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[cfg_attr(feature = "graphql", derive(async_graphql::Enum))]
#[serde(rename_all = "lowercase")]
pub enum DeckBadgeFormat {
    Png,
    Webp,
}

impl DeckBadgeFormat {
    pub fn mime(self) -> &'static str {
        match self {
            Self::Png => "image/png",
            Self::Webp => "image/webp",
        }
    }
}

/// One file of a deck badge's picture. As a file of a cyex.tv badge, without its byte `size`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
pub struct DeckBadgeFile {
    /// For example `2x.png`.
    pub name: String,
    pub format: DeckBadgeFormat,
    /// 18, 36, 72, 128, 256 or 512 px. Choose a file by this.
    pub width: u16,
    pub height: u16,
    /// The first frame of an animated badge.
    pub is_static: bool,
    /// The file's full address. Use it as given: it changes when the picture does, so a file can
    /// be cached for good.
    pub url: String,
    /// `image/png` or `image/webp`.
    pub mime: String,
}

/// A deck badge's picture. Square, 18 px at 1x.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
pub struct DeckBadgeImage {
    /// Smallest first. 18, 36 and 72 px are always there; larger ones when they exist. An
    /// animated badge has its animated files and, with `is_static`, the still ones.
    pub files: Vec<DeckBadgeFile>,
    pub animated: bool,
    /// The largest file's size in px.
    pub width: u32,
    pub height: u32,
}

/// A cyex deck chat badge, shown before a chatter's name.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
pub struct DeckCatalogBadge {
    /// A short name such as `founder`, not a number like a cyex.tv badge's ID.
    pub id: String,
    pub name: String,
    /// Shown when the badge is hovered. For a numbered badge, add ` #` and the wearer's `number`.
    pub tooltip: String,
    /// Null for `custom` (cyex Plus): there each wearer has a picture of their own.
    pub image: Option<DeckBadgeImage>,
}

/// Every cyex deck badge, for clients to cache (`GET /v1/deck/badges`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
pub struct DeckBadgeCatalog {
    pub badges: Vec<DeckCatalogBadge>,
}

/// One deck badge a chatter shows.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
pub struct ShownDeckBadge {
    /// The badge's ID in the catalog.
    pub badge_id: String,
    /// The wearer's number, on numbered badges only.
    pub number: Option<u32>,
    /// The wearer's own picture (`custom` only); null: the catalog's.
    pub image: Option<DeckBadgeImage>,
}

/// The deck badges one chatter shows. Only chatters showing one are listed.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
pub struct UserDeckBadges {
    pub platform_user_id: String,
    /// In display order, at most two: a badge they picked, then `custom`.
    pub badges: Vec<ShownDeckBadge>,
}

/// `GET /v1/deck/badges/users`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct UserDeckBadgesResult {
    pub users: Vec<UserDeckBadges>,
}

/// The query of `GET /v1/deck/badges/users`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct UserDeckBadgesQuery {
    /// `twitch` or `kick`. cyex deck badges belong to Twitch users today, so `kick` lists nobody.
    pub platform: Platform,
    /// Up to 100 platform user IDs, comma-separated. Leave it out for everyone who shows one.
    pub ids: Option<String>,
}
