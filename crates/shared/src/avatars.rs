//! Profile picture rules that need no database (ADR 0051): the file names and URLs of a picture,
//! which picture an account shows, and which picture an upload pushes out of the history.

use std::sync::OnceLock;

use crate::model::{AvatarSize, CustomAvatar};

/// How many pictures an account keeps to switch back to. A 6th upload drops the oldest.
pub const HISTORY_CAP: usize = 5;

/// Uploads per account per hour.
pub const UPLOADS_PER_HOUR: u32 = 10;

/// The sizes, smallest first, with their file name stems.
pub const SIZES: [(u32, &str); 4] = [(32, "1x"), (64, "2x"), (128, "4x"), (256, "8x")];

/// The size `avatar` (the one-string field) points at.
pub const DEFAULT_SIZE: u32 = 128;

static CDN_BASE: OnceLock<String> = OnceLock::new();

/// Sets where picture URLs point (`CYEX_TV_CDN_URL`), once, when a process starts. Account
/// summaries are made in many places with no state at hand, so the base is process-wide.
pub fn set_cdn_base(base: &str) {
    let _ = CDN_BASE.set(base.trim_end_matches('/').to_owned());
}

/// The base set at start, or empty (tests: the URLs are then paths).
pub fn cdn_base() -> &'static str {
    CDN_BASE.get().map_or("", String::as_str)
}

/// A picture's files under `base`, from its content hash.
pub fn custom_avatar(
    base: &str,
    sha256_hex: &str,
    animated: bool,
    animated_preferred: bool,
) -> CustomAvatar {
    let url = |stem: &str, still: bool| {
        let suffix = if still && animated { "_static" } else { "" };
        format!("{base}/avatars/{sha256_hex}/{stem}{suffix}.webp")
    };
    let sizes: Vec<AvatarSize> = SIZES
        .iter()
        .map(|&(size, stem)| AvatarSize {
            size,
            static_url: url(stem, true),
            animated_url: animated.then(|| url(stem, false)),
        })
        .collect();
    let default = sizes
        .iter()
        .find(|s| s.size == DEFAULT_SIZE)
        .cloned()
        .unwrap_or_else(|| sizes[0].clone());
    CustomAvatar {
        animated,
        animated_preferred,
        static_url: default.static_url,
        animated_url: default.animated_url,
        sizes,
    }
}

/// What marks the one URL of a picture that moves: a fragment, so the file fetched and its cache
/// stay the same, and a page that keeps motion down asks for the still frame only for these
/// (a still picture has no `_static` file).
pub const MOVING_MARK: &str = "#animated";

/// The one URL an account shows: its custom picture when one shows (animated, with
/// [`MOVING_MARK`], when it moves and the account prefers that), else its connection's picture.
pub fn effective_url(custom: Option<&CustomAvatar>, platform: Option<&str>) -> Option<String> {
    match custom {
        Some(c) => Some(match (&c.animated_url, c.animated_preferred) {
            (Some(animated), true) => format!("{animated}{MOVING_MARK}"),
            _ => c.static_url.clone(),
        }),
        None => platform.map(str::to_owned),
    }
}

/// Whether a custom picture shows: one is set, its files are made, and the account is a
/// subscriber now. Otherwise the connection's picture shows, and the history is kept.
pub fn custom_shows(has_current: bool, ready: bool, subscriber: bool) -> bool {
    has_current && ready && subscriber
}

/// Which picture a new upload pushes out: with [`HISTORY_CAP`] already kept, the oldest one
/// whose files couldn't be made, else the oldest that isn't the one shown. `history` is newest
/// first, each with whether it is the current one and whether it failed.
pub fn to_drop<T: Copy>(history: &[(T, bool, bool)]) -> Option<T> {
    if history.len() < HISTORY_CAP {
        return None;
    }
    let oldest = |failed_only: bool| {
        history
            .iter()
            .rev()
            .find(|&&(_, current, failed)| !current && (failed || !failed_only))
            .map(|&(id, _, _)| id)
    };
    oldest(true).or_else(|| oldest(false))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn urls_are_content_addressed_and_stills_have_their_own_name() {
        let still = custom_avatar("https://cdn.test", "ab", false, true);
        assert_eq!(still.static_url, "https://cdn.test/avatars/ab/4x.webp");
        assert_eq!(still.animated_url, None);
        assert_eq!(
            still.sizes.iter().map(|s| s.size).collect::<Vec<_>>(),
            [32, 64, 128, 256]
        );
        let moving = custom_avatar("https://cdn.test", "ab", true, true);
        assert_eq!(
            moving.static_url,
            "https://cdn.test/avatars/ab/4x_static.webp"
        );
        assert_eq!(
            moving.animated_url.as_deref(),
            Some("https://cdn.test/avatars/ab/4x.webp")
        );
        assert_eq!(
            moving.sizes[3].static_url,
            "https://cdn.test/avatars/ab/8x_static.webp"
        );
    }

    #[test]
    fn the_effective_picture_follows_the_preference_and_falls_back() {
        let twitch = Some("https://twitch.test/a.png");
        assert_eq!(effective_url(None, twitch).as_deref(), twitch);
        assert_eq!(effective_url(None, None), None);
        let moving = custom_avatar("", "ab", true, true);
        assert_eq!(
            effective_url(Some(&moving), twitch).as_deref(),
            Some("/avatars/ab/4x.webp#animated")
        );
        let still_pref = custom_avatar("", "ab", true, false);
        assert_eq!(
            effective_url(Some(&still_pref), twitch).as_deref(),
            Some("/avatars/ab/4x_static.webp")
        );
        let still = custom_avatar("", "cd", false, true);
        assert_eq!(
            effective_url(Some(&still), None).as_deref(),
            Some("/avatars/cd/4x.webp")
        );
    }

    #[test]
    fn a_custom_picture_shows_only_for_a_ready_one_of_a_subscriber() {
        assert!(custom_shows(true, true, true));
        assert!(!custom_shows(true, true, false), "lapsed: the connection's");
        assert!(!custom_shows(true, false, true), "still processing");
        assert!(!custom_shows(false, true, true), "switched off");
    }

    #[test]
    fn the_sixth_upload_drops_a_failed_one_else_the_oldest_that_is_not_shown() {
        assert_eq!(to_drop(&[(1, true, false), (2, false, false)]), None);
        let five = [
            (5, false, false),
            (4, false, false),
            (3, false, false),
            (2, false, false),
            (1, false, false),
        ];
        assert_eq!(to_drop(&five), Some(1));
        let oldest_shown = [
            (5, false, false),
            (4, false, false),
            (3, false, false),
            (2, false, false),
            (1, true, false),
        ];
        assert_eq!(to_drop(&oldest_shown), Some(2));
        let one_failed = [
            (5, false, false),
            (4, false, true),
            (3, false, false),
            (2, false, false),
            (1, false, false),
        ];
        assert_eq!(
            to_drop(&one_failed),
            Some(4),
            "a failed upload goes before a good picture"
        );
    }
}
