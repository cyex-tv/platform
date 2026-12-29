//! Offline screen rules that need no database (ADR 0093): the limits, the files made, the names of
//! the jobs, and the sentence shown for each way a conversion fails.

/// What an upload may be declared as. The media worker checks the bytes themselves.
pub const FORMATS: [&str; 7] = [
    "video/mp4",
    "video/quicktime",
    "video/webm",
    "image/gif",
    "image/png",
    "image/webp",
    "image/jpeg",
];

/// The largest file taken: 100 MB.
pub const MAX_BYTES: u64 = 104_857_600;

/// How long anything that moves may be.
pub const MIN_DURATION_MS: u32 = 1_000;
pub const MAX_DURATION_MS: u32 = 15_000;
/// Up to this passes and is cut at [`MAX_DURATION_MS`].
pub const MAX_SOURCE_DURATION_MS: u32 = 15_500;

/// The smallest and largest picture, for a wide one; a tall one has the sides swapped.
pub const MIN_WIDTH: u32 = 1280;
pub const MIN_HEIGHT: u32 = 720;
pub const MAX_WIDTH: u32 = 3840;
pub const MAX_HEIGHT: u32 = 2160;

/// The most frames a second in the files made.
pub const MAX_FPS: u32 = 30;

/// How many finished screens an account keeps.
pub const HISTORY: usize = 3;

/// Uploads an account may open in 24 hours, and how many may be in progress.
pub const UPLOADS_PER_DAY: u32 = 5;
pub const UPLOADS_IN_PROGRESS: u32 = 1;

/// One video file made: the picture is fitted inside `width` x `height`, never enlarged.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tier {
    /// Its name, in `files` and as `{height}.mp4`.
    pub height: u32,
    pub width: u32,
    pub max_bits_per_second: u32,
}

/// The files made, largest first.
pub const TIERS: [Tier; 3] = [
    Tier {
        height: 2160,
        width: 3840,
        max_bits_per_second: 16_000_000,
    },
    Tier {
        height: 1080,
        width: 1920,
        max_bits_per_second: 6_000_000,
    },
    Tier {
        height: 720,
        width: 1280,
        max_bits_per_second: 3_000_000,
    },
];

/// The still picture, and the sheet of six frames staff see.
pub const POSTER: &str = "poster.webp";
pub const FRAMES: &str = "frames.webp";

/// The file name of the tier `height`.
pub fn video_file(height: u32) -> String {
    format!("{height}.mp4")
}

/// Every file name a screen can have, for deleting and purging them.
pub fn all_files() -> Vec<String> {
    TIERS
        .iter()
        .map(|t| video_file(t.height))
        .chain([POSTER.to_owned(), FRAMES.to_owned()])
        .collect()
}

/// The jobs of the media worker: `{ "id": uuid }`, `{ "sha256": hex }` and `{ "id": uuid }`.
pub const JOB_CONVERT: &str = "offline_screen.convert";
pub const JOB_DELETE: &str = "offline_screen.delete";
pub const JOB_FORGET_UPLOAD: &str = "offline_screen.forget_upload";

/// `error_code` of a failed screen.
pub mod failure {
    pub const UNSUPPORTED_FORMAT: &str = "unsupported_format";
    pub const TOO_LARGE: &str = "too_large";
    pub const TOO_SHORT: &str = "too_short";
    pub const TOO_LONG: &str = "too_long";
    pub const TOO_SMALL: &str = "too_small";
    pub const TOO_BIG: &str = "too_big";
    pub const BLOCKED: &str = "blocked";
    pub const UNREADABLE: &str = "unreadable";
    pub const CONVERT_FAILED: &str = "convert_failed";
    pub const RESTRICTED: &str = "restricted";

    pub const ALL: [&str; 10] = [
        UNSUPPORTED_FORMAT,
        TOO_LARGE,
        TOO_SHORT,
        TOO_LONG,
        TOO_SMALL,
        TOO_BIG,
        BLOCKED,
        UNREADABLE,
        CONVERT_FAILED,
        RESTRICTED,
    ];

    /// The sentence stored in `error` and shown to the account.
    pub fn text(code: &str) -> &'static str {
        match code {
            UNSUPPORTED_FORMAT => {
                "This file type isn't supported. Use MP4, MOV, WebM, GIF, PNG, WebP or JPEG."
            }
            TOO_LARGE => "This file is over 100 MB.",
            TOO_SHORT => "This clip is shorter than 1 second.",
            TOO_LONG => "This clip is longer than 15 seconds.",
            TOO_SMALL => "This picture is smaller than 1280x720.",
            TOO_BIG => "This picture is larger than 3840x2160.",
            BLOCKED => "This file was removed by our staff and can't be used.",
            UNREADABLE => "This file couldn't be read. It may be damaged.",
            RESTRICTED => "You can't upload offline screens right now.",
            _ => "This file couldn't be converted. Try again or use another file.",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_files_have_the_names_of_the_adr() {
        assert_eq!(
            all_files(),
            [
                "2160.mp4",
                "1080.mp4",
                "720.mp4",
                "poster.webp",
                "frames.webp"
            ]
        );
    }

    #[test]
    fn every_failure_has_its_own_sentence() {
        let texts: std::collections::HashSet<_> =
            failure::ALL.iter().map(|c| failure::text(c)).collect();
        assert_eq!(texts.len(), failure::ALL.len());
        assert!(!texts.iter().any(|t| t.contains('\u{2014}')));
    }
}
