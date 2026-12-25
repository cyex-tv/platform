//! Seasonal emotes, phase 1 (ADR 0063): the API's shapes, and the rules that need no database
//! (season keys, names and windows, the similarity score and when a link needs a second moderator,
//! and the limits).

use chrono::{Datelike, NaiveDate};
use serde::{Deserialize, Serialize};

use crate::model::{AccountSummary, Emote};

/// A score below this (or no score at all) needs a second, different moderator.
pub const SECOND_REVIEW_BELOW: u8 = 70;
/// A dHash this many bits or fewer from a family member is "near-identical: probably a copy".
pub const NEAR_IDENTICAL_BITS: u32 = 4;
/// Family suggestions: within this many bits of a member.
pub const FAMILY_SUGGESTION_BITS: u32 = 8;
/// Family suggestions: name trigram similarity at least this.
pub const FAMILY_NAME_SIMILARITY: f32 = 0.5;
/// Family suggestions: at most this many, closest first.
pub const FAMILY_SUGGESTIONS_MAX: usize = 24;
/// Members a family may hold.
pub const FAMILY_MEMBERS_MAX: i64 = 200;

/// Suggesting a link needs an account at least this old.
pub const ACCOUNT_AGE_DAYS: i64 = 14;
/// Links one account may suggest in an hour (in memory, per instance).
pub const LINKS_PER_HOUR_ACCOUNT: u32 = 10;
/// Links one IP may suggest in an hour (in memory, per instance).
pub const LINKS_PER_HOUR_IP: u32 = 30;
/// Pending links one account may have made (in the database).
pub const PENDING_PER_CREATOR: i64 = 20;
/// Links one account may make in 24 hours (in the database).
pub const LINKS_PER_DAY: i64 = 40;

/// A reason (reject, report) is 1 to 500 characters.
pub const REASON_MAX: usize = 500;
/// A season name is 1 to 50 characters.
pub const SEASON_NAME_MAX: usize = 50;
/// A season key is 2 to 32 characters.
pub const SEASON_KEY_MAX: usize = 32;
/// A year's window is at most this many days past its start.
pub const YEAR_WINDOW_MAX_DAYS: i64 = 92;
/// The years a season's dates may be set for.
pub const YEARS: std::ops::RangeInclusive<i32> = 2000..=2200;

/// The 0 to 100 similarity of two dHashes `distance` bits apart: round(100 × (1 − d/64)).
pub fn similarity(distance: u32) -> u8 {
    let d = distance.min(64);
    // (6400 - 100d + 32) / 64 is the rounded value, in integers.
    u8::try_from((6400 - 100 * d + 32) / 64).unwrap_or(0)
}

/// The bits two stored dHashes (the bigint `files.dhash`) differ in.
pub fn distance(a: i64, b: i64) -> u32 {
    (a ^ b).count_ones()
}

/// Whether a link with `score` needs two different moderators.
pub fn needs_second(score: Option<u8>) -> bool {
    score.is_none_or(|s| s < SECOND_REVIEW_BELOW)
}

/// Whether `score` says "near-identical: probably a copy" (within [`NEAR_IDENTICAL_BITS`]).
pub fn near_identical(score: Option<u8>) -> bool {
    score.is_some_and(|s| s >= similarity(NEAR_IDENTICAL_BITS))
}

/// A season key: 2 to 32 of `a-z`, `0-9` and `_`, starting with a letter (the database's CHECK).
pub fn valid_key(key: &str) -> bool {
    let bytes = key.as_bytes();
    (2..=SEASON_KEY_MAX).contains(&bytes.len())
        && bytes[0].is_ascii_lowercase()
        && bytes
            .iter()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || *b == b'_')
}

/// A season name as stored: trimmed, spaces folded, 1 to 50 characters, no control or invisible
/// characters. `None` when it breaks a rule.
pub fn clean_name(raw: &str) -> Option<String> {
    let name = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    let length = name.chars().count();
    ((1..=SEASON_NAME_MAX).contains(&length) && !crate::text::has_unsafe(&name, false))
        .then_some(name)
}

/// A reason as stored: trimmed, 1 to 500 characters, no unsafe characters (line breaks are fine).
pub fn clean_reason(raw: &str) -> Option<String> {
    let reason = raw.trim();
    let length = reason.chars().count();
    ((1..=REASON_MAX).contains(&length) && !crate::text::has_unsafe(reason, true))
        .then(|| reason.to_owned())
}

/// A day of the year without a year: a season's default start or end. February 29 isn't one, so
/// a default window means the same days every year.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct MonthDay {
    pub month: u32,
    pub day: u32,
}

impl MonthDay {
    /// `month` 1 to 12 and a day that month has (February has 28).
    pub fn new(month: u32, day: u32) -> Option<Self> {
        let days = match month {
            1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
            4 | 6 | 9 | 11 => 30,
            2 => 28,
            _ => return None,
        };
        (1..=days).contains(&day).then_some(Self { month, day })
    }

    /// `MM-DD`, as the API takes and gives it.
    pub fn parse(raw: &str) -> Option<Self> {
        let (m, d) = raw.trim().split_once('-')?;
        if m.len() != 2 || d.len() != 2 || !m.bytes().chain(d.bytes()).all(|b| b.is_ascii_digit()) {
            return None;
        }
        Self::new(m.parse().ok()?, d.parse().ok()?)
    }

    /// As stored: month × 100 + day.
    pub fn stored(self) -> i16 {
        i16::try_from(self.month * 100 + self.day).unwrap_or(0)
    }

    /// From the stored number; `None` for a value that isn't a day.
    pub fn from_stored(value: i16) -> Option<Self> {
        let v = u32::try_from(value).ok()?;
        Self::new(v / 100, v % 100)
    }

    /// The day `date` falls on.
    pub fn of(date: NaiveDate) -> Self {
        Self {
            month: date.month(),
            day: date.day(),
        }
    }

    /// The date in `year`; February 29 never comes up (see [`MonthDay::new`]).
    pub fn in_year(self, year: i32) -> Option<NaiveDate> {
        NaiveDate::from_ymd_opt(year, self.month, self.day)
    }
}

impl std::fmt::Display for MonthDay {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:02}-{:02}", self.month, self.day)
    }
}

/// Whether `day` is inside the default window `start`..=`end`; an end before the start wraps
/// over the new year (December 20 to January 6).
pub fn in_window(start: MonthDay, end: MonthDay, day: MonthDay) -> bool {
    if start <= end {
        start <= day && day <= end
    } else {
        day >= start || day <= end
    }
}

/// The default window that starts in `year`, as dates: a wrapping window ends the next year.
pub fn window_in(start: MonthDay, end: MonthDay, year: i32) -> Option<(NaiveDate, NaiveDate)> {
    let from = start.in_year(year)?;
    let to = end.in_year(if end < start { year + 1 } else { year })?;
    Some((from, to))
}

/// The last day of the season's window that `day` is in, if it is in one. `years` are the dates
/// set for single years (year, first and last day); other years take the default window.
pub fn running_until(
    default: Option<(MonthDay, MonthDay)>,
    years: &[(i32, NaiveDate, NaiveDate)],
    day: NaiveDate,
) -> Option<NaiveDate> {
    // A window that wraps over the new year started last year.
    [day.year() - 1, day.year()].into_iter().find_map(|year| {
        let (from, to) = years
            .iter()
            .find(|y| y.0 == year)
            .map(|y| (y.1, y.2))
            .or_else(|| default.and_then(|(start, end)| window_in(start, end, year)))?;
        (from <= day && day <= to).then_some(to)
    })
}

/// A year's own dates: inside [`YEARS`], starting in that year, ending on or after the start and
/// at most [`YEAR_WINDOW_MAX_DAYS`] later. `None` names nothing wrong; the API says which rule.
pub fn valid_year_window(year: i32, starts_on: NaiveDate, ends_on: NaiveDate) -> bool {
    YEARS.contains(&year)
        && starts_on.year() == year
        && ends_on >= starts_on
        && (ends_on - starts_on).num_days() <= YEAR_WINDOW_MAX_DAYS
}

/// A date as the API takes it: `YYYY-MM-DD`.
pub fn parse_date(raw: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(raw.trim(), "%Y-%m-%d").ok()
}

/// The answers of the rules above, so every surface (GraphQL, the upload form) says the same.
pub mod errors {
    use axum::http::StatusCode;
    use chrono::{DateTime, Utc};

    use crate::error::ApiError;

    pub fn unknown_season() -> ApiError {
        ApiError::new(
            StatusCode::BAD_REQUEST,
            "unknown_season",
            "Pick one of the seasons listed.",
        )
    }

    pub fn bad_season(message: &str) -> ApiError {
        ApiError::new(StatusCode::BAD_REQUEST, "bad_season", message)
    }

    pub fn season_key_taken() -> ApiError {
        ApiError::new(
            StatusCode::CONFLICT,
            "season_key_taken",
            "Another season has that key or name.",
        )
    }

    pub fn bad_seasonal_upload(message: &str) -> ApiError {
        ApiError::new(StatusCode::BAD_REQUEST, "bad_seasonal_upload", message)
    }

    /// `allowed_from`: when the account is old enough.
    pub fn account_too_new(allowed_from: DateTime<Utc>) -> ApiError {
        ApiError::new(
            StatusCode::FORBIDDEN,
            "account_too_new",
            format!(
                "Accounts can suggest seasonal versions once they are {} days old: from {}.",
                super::ACCOUNT_AGE_DAYS,
                allowed_from.format("%Y/%m/%d %H:%M UTC")
            ),
        )
    }

    pub fn not_in_good_standing() -> ApiError {
        ApiError::new(
            StatusCode::FORBIDDEN,
            "not_in_good_standing",
            "Your account can't suggest seasonal versions right now.",
        )
    }

    /// `limit` reached: 20 pending, or 40 in a day.
    pub fn too_many_links(limit: i64, pending: bool) -> ApiError {
        let message = if pending {
            "You have 20 seasonal versions waiting for review. Wait until some are reviewed."
        } else {
            "You've suggested 40 seasonal versions in the last 24 hours. Try again tomorrow."
        };
        let n = u64::try_from(limit).unwrap_or(0);
        ApiError::limit("too_many_seasonal_links", message, n, n)
    }

    pub fn own_link() -> ApiError {
        ApiError::new(
            StatusCode::FORBIDDEN,
            "own_link",
            "You made this link or own its version, so another moderator reviews it.",
        )
    }

    pub fn second_moderator_needed() -> ApiError {
        ApiError::new(
            StatusCode::CONFLICT,
            "second_moderator_needed",
            "You approved this link already. Its similarity is low, so a second moderator decides it.",
        )
    }

    pub fn version_not_listed() -> ApiError {
        ApiError::new(
            StatusCode::CONFLICT,
            "version_not_listed",
            "Approve the version emote for the public listing first. A seasonal link never shows an unreviewed picture.",
        )
    }

    pub fn version_file_changed() -> ApiError {
        ApiError::new(
            StatusCode::CONFLICT,
            "version_file_changed",
            "The version's picture changed since this link was made. Reject it; a new link can be suggested.",
        )
    }

    pub fn version_same_file() -> ApiError {
        ApiError::new(
            StatusCode::CONFLICT,
            "version_same_file",
            "That's the same picture as the original, not a seasonal version.",
        )
    }

    pub fn version_in_family() -> ApiError {
        ApiError::new(
            StatusCode::CONFLICT,
            "version_in_family",
            "That emote is the original or one of its copies, not a seasonal version.",
        )
    }

    pub fn link_exists() -> ApiError {
        ApiError::new(
            StatusCode::CONFLICT,
            "link_exists",
            "That emote is already a version for this season, or waiting for review as one.",
        )
    }

    pub fn link_not_pending() -> ApiError {
        ApiError::new(
            StatusCode::CONFLICT,
            "link_not_pending",
            "This link was decided already.",
        )
    }

    pub fn link_not_reported() -> ApiError {
        ApiError::new(
            StatusCode::CONFLICT,
            "link_not_reported",
            "This link has no open reports.",
        )
    }

    pub fn family_conflict() -> ApiError {
        ApiError::new(
            StatusCode::CONFLICT,
            "family_conflict",
            "That emote is in another family. Merge the two families instead.",
        )
    }

    pub fn family_full(limit: i64) -> ApiError {
        let n = u64::try_from(limit).unwrap_or(0);
        ApiError::limit("family_full", "This family is full.", n, n)
    }
}

/// Where a link stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::Enum))]
#[serde(rename_all = "snake_case")]
pub enum SeasonalLinkState {
    /// Waiting for a moderator (or for the second one).
    Pending,
    Approved,
    Rejected,
}

impl SeasonalLinkState {
    pub const ALL: [Self; 3] = [Self::Pending, Self::Approved, Self::Rejected];

    /// The stored value.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Approved => "approved",
            Self::Rejected => "rejected",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|s| s.as_str() == raw)
    }
}

/// How a link was made.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::Enum))]
#[serde(rename_all = "snake_case")]
pub enum SeasonalLinkSource {
    /// With the version's upload.
    Upload,
    /// Later, from an emote page.
    Suggestion,
}

impl SeasonalLinkSource {
    /// The stored value.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Upload => "upload",
            Self::Suggestion => "suggestion",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        [Self::Upload, Self::Suggestion]
            .into_iter()
            .find(|s| s.as_str() == raw)
    }
}

/// A part of the Seasonal review tab.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::Enum))]
#[serde(rename_all = "snake_case")]
pub enum SeasonalQueueSection {
    /// Pending links, oldest first.
    Pending,
    /// Pending links with one approval, waiting for a second moderator.
    SecondApproval,
    /// Reported links not rejected yet: pulled until a moderator keeps or rejects them.
    Reported,
    /// Approved and rejected links, newest decision first.
    Decided,
}

/// One year's dates of a season.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
pub struct SeasonYear {
    /// The year the window starts in.
    pub year: i32,
    /// `YYYY-MM-DD`, included.
    pub starts_on: String,
    /// `YYYY-MM-DD`, included.
    pub ends_on: String,
}

/// A season from the list staff keep.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
pub struct Season {
    pub id: String,
    /// Stable: `christmas`, `lunar_new_year`.
    pub key: String,
    pub name: String,
    /// `MM-DD`, included; null for a moving season (its dates are in `years`).
    pub default_start: Option<String>,
    /// `MM-DD`, included; before the start, the window wraps over the new year.
    pub default_end: Option<String>,
    /// Its dates move each year (Easter, Lunar New Year).
    pub moving: bool,
    /// Retired: no new links.
    pub retired: bool,
    /// Dates set for single years, oldest first.
    pub years: Vec<SeasonYear>,
}

/// A season to add. Needs `seasons.manage`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::InputObject))]
pub struct SeasonInput {
    /// 2 to 32 of `a-z`, `0-9` and `_`, starting with a letter. Can't change later.
    pub key: String,
    /// 1 to 50 characters.
    pub name: String,
    /// `MM-DD`; with `defaultEnd`, or neither for a moving season.
    pub default_start: Option<String>,
    pub default_end: Option<String>,
}

/// A change to a season. Fields left out stay as they are.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::InputObject))]
pub struct SeasonUpdate {
    pub name: Option<String>,
    /// `MM-DD`; with `defaultEnd`.
    pub default_start: Option<String>,
    pub default_end: Option<String>,
    /// True: it becomes a moving season (no default window). Not with the dates.
    pub moving: Option<bool>,
    /// True retires it (no new links), false brings it back.
    pub retired: Option<bool>,
}

/// A seasonal version to suggest: `versionId` is the `season` version of `originalId`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::InputObject))]
pub struct SuggestSeasonalInput {
    pub version_id: String,
    pub original_id: String,
    /// The season's key.
    pub season: String,
}

/// A change to a link's season or original. Fields left out stay as they are; a change sends the
/// link back to review.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::InputObject))]
pub struct SeasonalLinkChange {
    /// The season's key.
    pub season: Option<String>,
    pub original_id: Option<String>,
}

/// Whether you may suggest seasonal versions now, and if not, why.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
pub struct SeasonalPermit {
    pub allowed: bool,
    /// The error code a suggestion would answer now (`account_too_new`,
    /// `not_in_good_standing`, `too_many_seasonal_links`, `forbidden`); null when allowed.
    pub code: Option<String>,
    /// What to tell the person; null when allowed.
    pub message: Option<String>,
    /// You review links (`seasonal.review`): the age, standing and hourly checks don't apply.
    pub reviewer: bool,
    /// When a too-new account may start suggesting (RFC 3339); null otherwise.
    pub allowed_from: Option<String>,
}

/// A served seasonal version, as anyone sees it on an emote page.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
pub struct SeasonalVersion {
    /// The link's ID (to report it).
    pub link_id: String,
    pub season: Season,
    /// The emote on the other side: the version on an original's page, the original on a
    /// version's page.
    pub emote: Emote,
}

/// The seasonal side of an emote page.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
pub struct EmoteSeasonal {
    /// Approved versions of this emote's family, by season, then oldest link first.
    pub versions: Vec<SeasonalVersion>,
    /// What this emote is an approved seasonal version of.
    pub version_of: Vec<SeasonalVersion>,
}

/// A report on a link, as moderators see it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
pub struct SeasonalLinkReport {
    pub id: String,
    /// Null once that account is gone.
    pub reporter: Option<AccountSummary>,
    pub reason: String,
    /// `open`, `kept` or `rejected`.
    pub state: String,
    pub created_at: String,
    pub resolved_at: Option<String>,
}

/// A family: copies of one emote.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
pub struct EmoteFamily {
    pub id: String,
    /// Oldest member first. Deleted members are left out.
    pub members: Vec<Emote>,
}

/// An emote that may be a copy of a family's members, for a moderator to confirm.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
pub struct FamilySuggestion {
    pub emote: Emote,
    /// 0 to 100 to the closest member; null without a hash to compare.
    pub similarity: Option<u32>,
    /// The same file as a member.
    pub same_file: bool,
}

/// A link, as moderators with `seasonal.review` see it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
pub struct SeasonalLink {
    pub id: String,
    pub state: SeasonalLinkState,
    pub season: Season,
    /// Null when the emote is gone.
    pub version: Option<Emote>,
    pub original: Option<Emote>,
    pub family_id: String,
    /// 0 to 100 to the closest family member; null without a hash to compare.
    pub similarity: Option<u32>,
    /// Two different moderators must approve it (a score below 70, or none).
    pub needs_second: bool,
    /// Within 4 bits of a family member: probably a copy, not a version.
    pub near_identical: bool,
    pub source: SeasonalLinkSource,
    /// Who made it; null once that account is gone.
    pub creator: Option<AccountSummary>,
    /// The first approval of a link that needs two.
    pub first_reviewer: Option<AccountSummary>,
    pub first_reviewed_at: Option<String>,
    pub second_reviewer: Option<AccountSummary>,
    /// Who approved (the last approval) or rejected it.
    pub decided_by: Option<AccountSummary>,
    pub decided_at: Option<String>,
    /// Why it was rejected.
    pub reason: Option<String>,
    /// Pulled by a report: not served until a moderator keeps or rejects it.
    pub pulled_at: Option<String>,
    pub open_reports: u32,
    /// The version's own public listing is approved (a link can't be approved before).
    pub version_listed: bool,
    /// The version's file isn't the one the link was made with: it isn't served.
    pub file_changed: bool,
    /// The emote is served as this version now (approved, not pulled, listed, same file).
    pub served: bool,
    pub created_at: String,
    pub queued_at: String,
}

/// One page of the Seasonal review tab.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
pub struct SeasonalLinkPage {
    pub items: Vec<SeasonalLink>,
    /// Every link in the section.
    pub total: u64,
    pub page: u32,
    pub per_page: u32,
}

/// A link with what a moderator needs to decide it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
pub struct SeasonalLinkDetail {
    pub link: SeasonalLink,
    /// The family the link points at, oldest member first.
    pub family: EmoteFamily,
    /// Every report on the link, newest first.
    pub reports: Vec<SeasonalLinkReport>,
    /// Other live links of the version (other seasons).
    pub other_links: Vec<SeasonalLink>,
}

/// How many links each section of the Seasonal review tab holds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
pub struct SeasonalCounts {
    pub pending: u64,
    pub second_approval: u64,
    pub reported: u64,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn md(m: u32, d: u32) -> MonthDay {
        MonthDay::new(m, d).unwrap()
    }

    fn date(y: i32, m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, d).unwrap()
    }

    #[test]
    fn similarity_is_the_rounded_share_of_equal_bits() {
        assert_eq!(similarity(0), 100);
        assert_eq!(similarity(64), 0);
        assert_eq!(similarity(100), 0);
        assert_eq!(similarity(32), 50);
        // 100 × (1 − 4/64) = 93.75, 100 × (1 − 19/64) = 70.3, 100 × (1 − 20/64) = 68.75.
        assert_eq!(similarity(4), 94);
        assert_eq!(similarity(5), 92);
        assert_eq!(similarity(19), 70);
        assert_eq!(similarity(20), 69);
        for d in 0..=64 {
            let exact = 100.0 * (1.0 - f64::from(d) / 64.0);
            assert_eq!(f64::from(similarity(d)), exact.round(), "{d}");
        }
    }

    #[test]
    fn distance_counts_differing_bits_of_the_stored_bigint() {
        assert_eq!(distance(0, 0), 0);
        assert_eq!(distance(0, -1), 64);
        assert_eq!(distance(0b1011, 0b0001), 2);
        assert_eq!(distance(i64::MIN, 0), 1);
    }

    #[test]
    fn a_low_or_missing_score_needs_a_second_moderator() {
        assert!(needs_second(None));
        assert!(needs_second(Some(0)));
        assert!(needs_second(Some(69)));
        assert!(!needs_second(Some(70)));
        assert!(!needs_second(Some(100)));
        assert!(near_identical(Some(94)));
        assert!(near_identical(Some(100)));
        assert!(!near_identical(Some(93)));
        assert!(!near_identical(None));
    }

    #[test]
    fn keys_names_and_reasons() {
        for good in ["christmas", "lunar_new_year", "x1", "pride2027"] {
            assert!(valid_key(good), "{good}");
        }
        for bad in [
            "",
            "x",
            "1abc",
            "_abc",
            "Christmas",
            "new year",
            "noël",
            &"a".repeat(33),
        ] {
            assert!(!valid_key(bad), "{bad}");
        }
        assert!(valid_key(&"a".repeat(32)));
        assert_eq!(
            clean_name("  Lunar   New\tYear ").as_deref(),
            Some("Lunar New Year")
        );
        assert_eq!(clean_name("   "), None);
        assert_eq!(clean_name(&"n".repeat(51)), None);
        assert!(clean_name(&"n".repeat(50)).is_some());
        assert_eq!(clean_name("Xmas\u{202e}"), None);
        assert_eq!(
            clean_reason("  not a version \n").as_deref(),
            Some("not a version")
        );
        assert_eq!(clean_reason(" "), None);
        assert_eq!(clean_reason(&"r".repeat(501)), None);
        assert!(clean_reason(&"r".repeat(500)).is_some());
        assert_eq!(clean_reason("zero\u{200b}width"), None);
    }

    #[test]
    fn month_days_parse_and_round_trip() {
        assert_eq!(MonthDay::parse("12-01"), Some(md(12, 1)));
        assert_eq!(MonthDay::parse(" 06-30 "), Some(md(6, 30)));
        for bad in [
            "12-1", "1-01", "13-01", "00-10", "02-29", "04-31", "12/01", "ab-cd", "", "+1-01",
        ] {
            assert_eq!(MonthDay::parse(bad), None, "{bad}");
        }
        assert_eq!(md(12, 1).stored(), 1201);
        assert_eq!(MonthDay::from_stored(1201), Some(md(12, 1)));
        assert_eq!(MonthDay::from_stored(1301), None);
        assert_eq!(MonthDay::from_stored(-5), None);
        assert_eq!(md(3, 7).to_string(), "03-07");
        assert_eq!(MonthDay::of(date(2026, 12, 24)), md(12, 24));
    }

    #[test]
    fn windows_include_both_days_and_may_wrap() {
        let (start, end) = (md(12, 1), md(12, 26));
        assert!(in_window(start, end, md(12, 1)));
        assert!(in_window(start, end, md(12, 26)));
        assert!(!in_window(start, end, md(12, 27)));
        assert!(!in_window(start, end, md(11, 30)));
        // Over the new year.
        let (start, end) = (md(12, 20), md(1, 6));
        assert!(in_window(start, end, md(12, 31)));
        assert!(in_window(start, end, md(1, 1)));
        assert!(in_window(start, end, md(1, 6)));
        assert!(!in_window(start, end, md(1, 7)));
        assert!(!in_window(start, end, md(12, 19)));
        // One day.
        assert!(in_window(md(10, 31), md(10, 31), md(10, 31)));
        assert!(!in_window(md(10, 31), md(10, 31), md(11, 1)));
        assert_eq!(
            window_in(md(12, 20), md(1, 6), 2026),
            Some((date(2026, 12, 20), date(2027, 1, 6)))
        );
        assert_eq!(
            window_in(md(10, 17), md(11, 1), 2027),
            Some((date(2027, 10, 17), date(2027, 11, 1)))
        );
    }

    #[test]
    fn year_windows_are_checked() {
        assert!(valid_year_window(2027, date(2027, 3, 26), date(2027, 4, 5)));
        assert!(valid_year_window(
            2027,
            date(2027, 12, 30),
            date(2028, 1, 10)
        ));
        assert!(!valid_year_window(
            2027,
            date(2026, 3, 26),
            date(2027, 4, 5)
        ));
        assert!(!valid_year_window(
            2027,
            date(2027, 4, 5),
            date(2027, 3, 26)
        ));
        assert!(!valid_year_window(2027, date(2027, 1, 1), date(2027, 6, 1)));
        assert!(!valid_year_window(1999, date(1999, 1, 1), date(1999, 1, 2)));
        assert_eq!(parse_date("2027-03-26"), Some(date(2027, 3, 26)));
        assert_eq!(parse_date("2027-02-29"), None);
        assert_eq!(parse_date("26.03.2027"), None);
    }

    #[test]
    fn states_and_sources_round_trip() {
        for s in SeasonalLinkState::ALL {
            assert_eq!(SeasonalLinkState::parse(s.as_str()), Some(s));
        }
        assert_eq!(SeasonalLinkState::parse("open"), None);
        for s in [SeasonalLinkSource::Upload, SeasonalLinkSource::Suggestion] {
            assert_eq!(SeasonalLinkSource::parse(s.as_str()), Some(s));
        }
    }
}
