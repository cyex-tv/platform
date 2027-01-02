//! The site announcement, notification preferences and the public collection, in the API's
//! shapes. Re-exported from `model`.

use serde::{Deserialize, Serialize};

use crate::model::{Emote, GrantKind, GrantSource};

/// What an announcement is about: its icon and tone under the header.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::Enum))]
#[serde(rename_all = "lowercase")]
pub enum AnnouncementKind {
    /// News, a tip.
    Info,
    /// Downtime or something not working.
    Maintenance,
    /// An event or a sale, often with an emote or a badge.
    Campaign,
}

impl AnnouncementKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Info => "info",
            Self::Maintenance => "maintenance",
            Self::Campaign => "campaign",
        }
    }

    pub fn parse(raw: &str) -> Self {
        match raw {
            "maintenance" => Self::Maintenance,
            "campaign" => Self::Campaign,
            _ => Self::Info,
        }
    }
}

/// Where an announcement shows (it may have more than one).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::Enum))]
#[serde(rename_all = "lowercase")]
pub enum AnnouncementType {
    /// The line under the header (what every announcement was before types).
    Banner,
    /// A window shown when the site is opened, once per visitor and text.
    Popup,
    /// An item in every signed-in account's notification list.
    Inbox,
}

impl AnnouncementType {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Banner => "banner",
            Self::Popup => "popup",
            Self::Inbox => "inbox",
        }
    }

    /// `None` for a word that isn't a type.
    pub fn parse(raw: &str) -> Option<Self> {
        match raw {
            "banner" => Some(Self::Banner),
            "popup" => Some(Self::Popup),
            "inbox" => Some(Self::Inbox),
            _ => None,
        }
    }
}

/// An announcement staff put up: a line under the header, a pop-up, an inbox item, or several.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
pub struct Announcement {
    pub id: String,
    pub kind: AnnouncementKind,
    /// The line itself, 1 to 200 characters. Plain text.
    pub text: String,
    /// An `https://` address or a path on cyex.tv (`/shop`).
    pub link_url: Option<String>,
    /// The link's words; empty means "Learn more".
    pub link_label: Option<String>,
    /// An emote shown small beside the line, while it is approved and public.
    pub emote: Option<Emote>,
    /// A badge (from `cosmetics`) shown small beside the line.
    pub badge_id: Option<String>,
    /// Where it shows: one or more of `BANNER`, `POPUP` and `INBOX`.
    pub types: Vec<AnnouncementType>,
    /// The heading of the pop-up and of the inbox item, 1 to 80 characters. Empty for a banner
    /// alone.
    pub title: Option<String>,
    /// The longer text of the pop-up and of the inbox item, up to 1000 characters, with line
    /// breaks. Empty: `text` is used.
    pub details: Option<String>,
    /// Empty: from when it was made.
    pub starts_at: Option<String>,
    /// Empty: until staff end it.
    pub ends_at: Option<String>,
    /// When staff ended it early.
    pub ended_at: Option<String>,
    pub created_at: String,
    pub updated_at: String,
    /// Shown right now.
    pub live: bool,
}

/// What `createAnnouncement` makes and `updateAnnouncement` replaces it with.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::InputObject))]
#[cfg_attr(feature = "graphql", graphql(name = "AnnouncementInput"))]
pub struct AnnouncementInput {
    pub kind: AnnouncementKind,
    /// 1 to 200 characters, one line.
    pub text: String,
    /// `https://…` or a path on cyex.tv starting with `/`, up to 500 characters.
    pub link_url: Option<String>,
    /// Up to 40 characters; only with `linkUrl`.
    pub link_label: Option<String>,
    /// An approved emote's ID.
    pub emote_id: Option<String>,
    /// A badge's ID.
    pub badge_id: Option<String>,
    /// Where it shows; empty or left out: `BANNER` only. `POPUP` and `INBOX` need a `title`.
    pub types: Option<Vec<AnnouncementType>>,
    /// 1 to 80 characters; required with `POPUP` or `INBOX`.
    pub title: Option<String>,
    /// Up to 1000 characters, line breaks allowed; the pop-up's and inbox item's text (`text`
    /// when empty).
    pub details: Option<String>,
    /// RFC 3339.
    pub starts_at: Option<String>,
    /// RFC 3339, in the future and after `startsAt`.
    pub ends_at: Option<String>,
}

/// One kind of notification and what the account chose for it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
pub struct NotificationPref {
    /// For example `emote.approved` (the same as `Notification.kind`).
    pub kind: String,
    /// Created at all. Off: nothing is stored for this kind.
    pub notify: bool,
    /// Pops up on the website when it arrives.
    pub toast: bool,
    /// Can't be turned off (a hand-over waiting for your answer, a takedown).
    pub required: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::InputObject))]
#[cfg_attr(feature = "graphql", graphql(name = "NotificationPrefInput"))]
pub struct NotificationPrefInput {
    pub kind: String,
    pub notify: bool,
    pub toast: bool,
}

/// One badge or paint in a public collection: what it is, since when and how it came. Never who
/// gave it, why, or what it cost.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
pub struct CollectionItem {
    /// `BADGE` or `PAINT`.
    pub kind: GrantKind,
    /// The badge's or paint's ID in `cosmetics`.
    pub cosmetic_id: String,
    pub name: String,
    pub owned_since: String,
    /// `STAFF`, `PURCHASE` (the shop), `CODE` or `EVENT`.
    pub source: GrantSource,
}

/// The badges and paints an account owns, when it shows them.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
pub struct AccountCollection {
    pub account_id: String,
    /// Shown on the public profile. The owner sees their own collection either way.
    pub public: bool,
    /// Newest first.
    pub items: Vec<CollectionItem>,
}

/// How a message from staff looks.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::Enum))]
#[serde(rename_all = "lowercase")]
pub enum StaffMessageTone {
    Info,
    Warning,
}

impl StaffMessageTone {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Info => "info",
            Self::Warning => "warning",
        }
    }

    /// The tone a stored word names; anything unknown reads as `INFO`.
    pub fn parse(raw: &str) -> Self {
        match raw {
            "warning" => Self::Warning,
            _ => Self::Info,
        }
    }
}

/// A message staff wrote to you (ADR 0123), for as long as you haven't closed it everywhere.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
pub struct StaffMessage {
    pub id: String,
    pub tone: StaffMessageTone,
    pub title: String,
    /// Plain text, line breaks allowed.
    pub text: String,
    /// The name of who wrote it; null when it was sent as cyex.tv.
    pub sender_name: Option<String>,
    /// Where it still shows: `BANNER`, `POPUP` or both.
    pub open: Vec<AnnouncementType>,
    pub created_at: String,
}

/// What `sendStaffMessage` sends.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::InputObject))]
#[cfg_attr(feature = "graphql", graphql(name = "StaffMessageInput"))]
pub struct StaffMessageInput {
    /// Whom it goes to: 1 to 100 accounts.
    pub account_ids: Vec<String>,
    pub tone: StaffMessageTone,
    /// Where it shows: one or more.
    pub types: Vec<AnnouncementType>,
    /// 1 to 80 characters, one line.
    pub title: String,
    /// 1 to 1000 characters, line breaks allowed.
    pub text: String,
    /// Say who wrote it. Off: it comes from cyex.tv.
    pub show_sender: bool,
}

/// A message staff sent, as staff see it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
pub struct SentStaffMessage {
    pub id: String,
    pub tone: StaffMessageTone,
    pub types: Vec<AnnouncementType>,
    pub title: String,
    pub text: String,
    /// The recipients read who wrote it.
    pub show_sender: bool,
    /// Who wrote it, whether the recipients know or not. Null once that account is gone.
    pub sent_by: Option<crate::model::AccountSummary>,
    pub created_at: String,
    pub withdrawn_at: Option<String>,
    /// How many accounts it went to.
    pub recipient_count: u32,
    /// How many of them closed it or read it in their inbox.
    pub seen_count: u32,
}

/// Someone a message went to.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
pub struct StaffMessageRecipient {
    pub account: crate::model::AccountSummary,
    /// When they first closed it or read it; null when they haven't.
    pub seen_at: Option<String>,
}

/// What anyone may know of a restriction on an account: that there is one, and whether it ends.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
pub struct PublicRestriction {
    /// The whole account is restricted, so nothing else of it is public. Otherwise only some
    /// features are.
    pub whole_account: bool,
    /// It ends by itself. False: indefinite.
    pub temporary: bool,
}

/// What a restriction on your own account stops.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::Enum))]
pub enum OwnRestrictionKind {
    Uploads,
    Tickets,
    BugReports,
    Avatars,
    OfflineScreens,
}

/// A restriction running on your own account.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
pub struct OwnRestriction {
    pub kind: OwnRestrictionKind,
    /// When it ends; null: indefinite.
    pub ends_at: Option<String>,
}
