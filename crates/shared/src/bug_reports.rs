//! Bug reports (ADR 0062), in the API's shapes, and the text rules that need no database.

use serde::{Deserialize, Serialize};

use crate::model::AccountSummary;

/// A summary is 3 to 120 characters after trimming.
pub const SUMMARY_MIN: usize = 3;
pub const SUMMARY_MAX: usize = 120;
/// Details are at most 4.000 characters after trimming (empty is fine).
pub const DETAILS_MAX: usize = 4000;
/// The page is cut to this many characters.
pub const PAGE_MAX: usize = 500;
/// The client line is cut to this many characters.
pub const CLIENT_MAX: usize = 300;
/// One bug report per account in this many minutes.
pub const MINUTES_BETWEEN: i64 = 10;

/// Where a bug report stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::Enum))]
#[serde(rename_all = "snake_case")]
pub enum BugReportStatus {
    Open,
    InProgress,
    Done,
    /// Not a bug, won't fix, or a duplicate.
    Closed,
}

impl BugReportStatus {
    pub const ALL: [Self; 4] = [Self::Open, Self::InProgress, Self::Done, Self::Closed];

    /// The stored value.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::InProgress => "in_progress",
            Self::Done => "done",
            Self::Closed => "closed",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|s| s.as_str() == raw)
    }

    /// Done or closed: the report has `done_at` set.
    pub fn finished(self) -> bool {
        matches!(self, Self::Done | Self::Closed)
    }
}

/// How urgent a bug report is. Empty until someone sets it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::Enum))]
#[serde(rename_all = "snake_case")]
pub enum BugReportPriority {
    Low,
    Medium,
    High,
    Critical,
}

impl BugReportPriority {
    pub const ALL: [Self; 4] = [Self::Low, Self::Medium, Self::High, Self::Critical];

    /// The stored value.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Low => "low",
            Self::Medium => "medium",
            Self::High => "high",
            Self::Critical => "critical",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|p| p.as_str() == raw)
    }
}

/// A bug report to file.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::InputObject))]
pub struct BugReportInput {
    /// One line: 3 to 120 characters after trimming.
    pub summary: String,
    /// What happened: up to 4.000 characters after trimming; may be empty.
    pub details: String,
    /// The site-relative path and query you were on, starting with `/` (else `/` is kept), up to
    /// 500 characters.
    pub page: String,
    /// One line the site builds (browser, window size, theme, input), up to 300 characters.
    pub client: String,
}

/// A bug report, as staff with `bugs.view` or `bugs.manage` see it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
pub struct BugReport {
    pub id: String,
    pub summary: String,
    pub details: String,
    pub page: String,
    pub client: String,
    pub status: BugReportStatus,
    /// Null until someone sets it.
    pub priority: Option<BugReportPriority>,
    /// Who filed it; null once that account is gone.
    pub reporter: Option<AccountSummary>,
    /// Who is on it; null while nobody is.
    pub assignee: Option<AccountSummary>,
    pub created_at: String,
    pub updated_at: String,
    /// When it became done or closed; null while open or in progress.
    pub done_at: Option<String>,
}

/// Which bug reports to list.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::InputObject))]
pub struct BugReportFilter {
    /// Empty: OPEN and IN_PROGRESS.
    pub statuses: Option<Vec<BugReportStatus>>,
    pub priority: Option<BugReportPriority>,
    /// "me" or an account ID; "none" for unassigned.
    pub assignee: Option<String>,
}

/// One page of bug reports, newest first.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
pub struct BugReportPage {
    pub items: Vec<BugReport>,
    /// Every report the filter matches.
    pub total: u64,
    pub page: u32,
    pub per_page: u32,
}

/// How many bug reports there are in each status.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "graphql", derive(async_graphql::SimpleObject))]
pub struct BugReportCounts {
    pub open: u64,
    pub in_progress: u64,
    pub done: u64,
    pub closed: u64,
    /// Open and in progress, assigned to you.
    pub mine: u64,
}

/// Hidden characters that reorder or hide text (bidi controls, zero-width spaces), so a report
/// can't spoof what staff read. The emoji joiner and emoji presentation selectors stay, or emoji
/// typed in a report would fall apart.
fn hides(c: char) -> bool {
    crate::text::is_hidden(c) && !matches!(c, '\u{200D}' | '\u{FE0E}' | '\u{FE0F}')
}

/// `raw` as one line: line breaks and tabs as spaces, other control and hidden characters taken
/// out, trimmed and cut to `max` characters.
pub fn one_line(raw: &str, max: usize) -> String {
    let line: String = raw
        .chars()
        .filter_map(|c| match c {
            '\n' | '\r' | '\t' => Some(' '),
            c if c.is_control() || hides(c) => None,
            c => Some(c),
        })
        .collect();
    line.trim()
        .chars()
        .take(max)
        .collect::<String>()
        .trim_end()
        .to_owned()
}

/// Details as stored: line breaks kept (as `\n`), tabs as spaces, other control and hidden
/// characters taken out, trimmed. Not cut: too long is an error.
pub fn details_text(raw: &str) -> String {
    let text: String = raw
        .replace("\r\n", "\n")
        .chars()
        .filter_map(|c| match c {
            '\n' => Some('\n'),
            '\r' | '\t' => Some(' '),
            c if c.is_control() || hides(c) => None,
            c => Some(c),
        })
        .collect();
    text.trim().to_owned()
}

/// The page as stored: one line, at most [`PAGE_MAX`] characters, and starting with `/` (a
/// site-relative path); anything else is kept as `/`. `//host` and `/\host` are not paths on the
/// site either: browsers read both as another host.
pub fn page_path(raw: &str) -> String {
    let page = one_line(raw, PAGE_MAX);
    if page.starts_with('/') && !page.starts_with("//") && !page.starts_with("/\\") {
        page
    } else {
        "/".to_owned()
    }
}

/// Whole minutes until another bug report may be sent, rounded up and at least 1, from the
/// seconds left.
pub fn minutes_left(seconds_left: i64) -> i64 {
    ((seconds_left + 59) / 60).max(1)
}

/// What the `bug_report_too_soon` error says.
pub fn too_soon_message(minutes: i64) -> String {
    let minutes = minutes.max(1);
    let unit = if minutes == 1 { "minute" } else { "minutes" };
    format!("You can send another bug report in {minutes} {unit}.")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_round_trip() {
        for s in BugReportStatus::ALL {
            assert_eq!(BugReportStatus::parse(s.as_str()), Some(s));
        }
        for p in BugReportPriority::ALL {
            assert_eq!(BugReportPriority::parse(p.as_str()), Some(p));
        }
        assert_eq!(BugReportStatus::parse("IN_PROGRESS"), None);
        assert!(BugReportStatus::Closed.finished() && !BugReportStatus::InProgress.finished());
    }

    #[test]
    fn the_wait_message_names_the_minutes() {
        assert_eq!(
            too_soon_message(7),
            "You can send another bug report in 7 minutes."
        );
        assert_eq!(
            too_soon_message(1),
            "You can send another bug report in 1 minute."
        );
        assert_eq!(
            too_soon_message(0),
            "You can send another bug report in 1 minute."
        );
        assert_eq!(minutes_left(1), 1);
        assert_eq!(minutes_left(60), 1);
        assert_eq!(minutes_left(61), 2);
        assert_eq!(minutes_left(599), 10);
        assert_eq!(minutes_left(0), 1);
    }

    #[test]
    fn hidden_characters_are_taken_out_but_emoji_stay_whole() {
        assert_eq!(one_line("abc\u{202E}fed\u{200B}", 50), "abcfed");
        assert_eq!(details_text("a\u{2066}b\nc\u{FEFF}"), "ab\nc");
        let family = "\u{1F468}\u{200D}\u{1F469}\u{200D}\u{1F467}";
        assert_eq!(one_line(family, 50), family);
        assert_eq!(details_text("\u{2764}\u{FE0F}"), "\u{2764}\u{FE0F}");
    }

    #[test]
    fn pages_are_site_paths() {
        assert_eq!(page_path("/emotes?q=pog"), "/emotes?q=pog");
        assert_eq!(page_path("  /admin/bugs \n"), "/admin/bugs");
        assert_eq!(page_path("https://evil.example/"), "/");
        assert_eq!(page_path("//evil.example/x"), "/");
        assert_eq!(page_path("/\\evil.example/x"), "/");
        assert_eq!(page_path(""), "/");
        assert_eq!(page_path("/a\u{0}b\u{7}c"), "/abc");
        let long = format!("/{}", "x".repeat(900));
        assert_eq!(page_path(&long).chars().count(), PAGE_MAX);
    }

    #[test]
    fn text_loses_control_characters() {
        assert_eq!(one_line("  Broken\tbutton\r\n ", 120), "Broken button");
        assert_eq!(one_line("a\u{0}b\u{85}c", 120), "abc");
        assert_eq!(one_line("Firefox 140, 1920x1080", 7), "Firefox");
        assert_eq!(
            details_text(" line one\r\nline\ttwo\u{1b}[31m\n\n "),
            "line one\nline two[31m"
        );
        assert_eq!(details_text(" \n\t "), "");
    }
}
