//! Animated offline screens (ADR 0093).

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use super::{AccountSummary, AvatarBlock, AvatarRestriction};

/// Where an upload is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[cfg_attr(feature = "graphql", derive(async_graphql::Enum))]
#[serde(rename_all = "lowercase")]
pub enum OfflineScreenState {
    /// Waiting for its bytes, or for `finalize`.
    Uploading,
    /// Being read and checked.
    Checking,
    /// Its files are being made (`progress`).
    Converting,
    Ready,
    /// It can't be used (`errorCode`, `error`).
    Failed,
}

impl OfflineScreenState {
    pub fn parse(raw: &str) -> Self {
        match raw {
            "uploading" => Self::Uploading,
            "checking" => Self::Checking,
            "converting" => Self::Converting,
            "ready" => Self::Ready,
            _ => Self::Failed,
        }
    }
}

/// One video file of an offline screen (MP4, no sound).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
pub struct OfflineScreenFile {
    /// 2160, 1080 or 720: the picture fits inside 3840x2160, 1920x1080 or 1280x720.
    pub height: u32,
    pub url: String,
    pub bytes: u64,
}

/// One uploaded offline screen.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
pub struct OfflineScreen {
    pub id: String,
    pub state: OfflineScreenState,
    /// 0 to 100 while `CONVERTING`; 100 once `READY`.
    pub progress: u32,
    /// Why it can't be used (`FAILED`): `unsupported_format`, `too_large`, `too_short`,
    /// `too_long`, `too_small`, `too_big`, `blocked`, `unreadable`, `convert_failed` or
    /// `restricted`.
    pub error_code: Option<String>,
    /// The same as a sentence.
    pub error: Option<String>,
    /// It moves. False until the file has been read.
    pub animated: bool,
    /// The uploaded file's size and length; null until it has been read.
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub duration_ms: Option<u32>,
    /// It flashes strongly: clients show the poster until the viewer presses play.
    pub flashing: bool,
    pub created_at: String,
    /// The still picture, once `READY`.
    pub poster_url: Option<String>,
    /// Largest first; empty for a still, and until `READY`.
    pub files: Vec<OfflineScreenFile>,
}

/// The upload rules for offline screens.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
pub struct OfflineScreenLimits {
    pub max_bytes: u64,
    /// For anything that moves.
    pub min_duration_ms: u32,
    pub max_duration_ms: u32,
    /// For a wide picture; a tall one has the sides swapped.
    pub min_width: u32,
    pub min_height: u32,
    pub max_width: u32,
    pub max_height: u32,
    /// The most frames a second in the files made.
    pub max_fps: u32,
    /// How many finished screens are kept to switch back to.
    pub history: u32,
    /// Uploads in 24 hours.
    pub uploads_per_day: u32,
    /// The content types taken.
    pub formats: Vec<String>,
}

/// Your offline screens (`myOfflineScreens`): what shows and where, the history, and what you may
/// do.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
pub struct MyOfflineScreens {
    /// This server has offline screens. When false, uploads answer `offline_screens_off`.
    pub enabled: bool,
    /// A subscriber now: uploads, and the screen shows. Otherwise everything is kept and shows
    /// again on resubscribing.
    pub subscribed: bool,
    /// The screen set. It shows only while `subscribed`.
    pub current: Option<OfflineScreen>,
    /// Newest first: the finished ones kept, and an upload in progress or the last failed one.
    pub history: Vec<OfflineScreen>,
    /// It shows on your Twitch channel.
    pub twitch: bool,
    /// It shows on your Kick channel.
    pub kick: bool,
    /// Set while staff stop you uploading.
    pub blocked: Option<AvatarBlock>,
    /// Uploads left in the last 24 hours' allowance.
    pub uploads_left: u32,
    pub limits: OfflineScreenLimits,
}

/// An account's offline screen, as staff see it (`accountOfflineScreen`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
pub struct AdminOfflineScreen {
    /// The screen set, whether or not it shows now.
    pub current: Option<OfflineScreen>,
    /// It shows now, on one platform at least.
    pub shown: bool,
    /// How many finished screens the account keeps.
    pub screens: u32,
    /// The running stop on uploading, if any.
    pub restriction: Option<AvatarRestriction>,
}

/// The tabs of the staff queue (`offlineScreenQueue`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[cfg_attr(feature = "graphql", derive(async_graphql::Enum))]
#[serde(rename_all = "lowercase")]
pub enum OfflineScreenTab {
    /// Finished screens, newest first.
    Recent,
    /// Screens with open reports, the longest waiting first.
    Reported,
    /// Staff removals, newest first.
    Removed,
}

/// One line of the staff queue. `RECENT` and `REPORTED` have a screen; `REMOVED` has only who,
/// when and why.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
pub struct OfflineScreenEntry {
    /// The screen's ID, or the removal's.
    pub id: String,
    /// When it was finished, first reported or removed.
    pub at: String,
    /// Whose screen it is; null when the account is gone.
    pub account: Option<AccountSummary>,
    pub screen: Option<OfflineScreen>,
    /// Six frames in one picture, 3 by 2; null for a still.
    pub frames_url: Option<String>,
    /// It shows now, on one platform at least.
    pub shown: bool,
    pub open_reports: u32,
    /// What the open reports say, newest first, at most 20; for a removal, its reason.
    pub reasons: Vec<String>,
    pub removed_by: Option<AccountSummary>,
    /// The file's SHA-256, as hex.
    pub sha256: Option<String>,
    /// The file can't be uploaded again (`liftOfflineScreenBlock` undoes that).
    pub blocked: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
pub struct OfflineScreenPage {
    pub items: Vec<OfflineScreenEntry>,
    /// Pass as `after` for the next page; null on the last.
    pub next: Option<String>,
}

/// The screen a channel shows while offline (`GET /v1/offline-screens/{platform}/{channel_id}`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct ChannelOfflineScreen {
    pub id: String,
    /// It moves: `files` has the videos. Otherwise only the poster.
    pub animated: bool,
    pub width: u32,
    pub height: u32,
    /// Null for a still.
    pub duration_ms: Option<u32>,
    /// It flashes strongly: show the poster with a play button.
    pub flashing: bool,
    pub poster_url: String,
    /// Largest first.
    pub files: Vec<OfflineScreenFile>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct ChannelOfflineScreenResult {
    /// Null when the channel shows none.
    pub screen: Option<ChannelOfflineScreen>,
}
