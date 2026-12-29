//! The media worker (ADR 0093): converts uploaded offline screens with ffmpeg and deletes their
//! files. Its own container, so a heavy or broken video never holds up emotes, and no other
//! service has ffmpeg in it.
//!
//! - [`sniff`], [`probe`]: what the upload is, and whether it is within the limits;
//! - [`flash`], [`convert`]: the flash check and the files made;
//! - [`run`], [`sandbox`]: how ffmpeg is started, and the wall around it;
//! - [`jobs`], [`clean`]: the queue's jobs, and the rounds that tidy up.

use cyex_tv_shared::offline_screens::failure;

pub mod clean;
pub mod convert;
pub mod flash;
pub mod jobs;
pub mod probe;
pub mod run;
pub mod sandbox;
pub mod sniff;

/// The upload's name in the job's folder.
pub const INPUT: &str = "input";

/// Why an upload didn't become a screen.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum Failure {
    /// The file's own fault, with its `error_code`: trying again won't help.
    #[error("{0}")]
    File(&'static str),
    /// Something around it went wrong; worth another try.
    #[error("{0}")]
    Retry(String),
    /// Nobody waits for it any more: deleted, or already failed by someone else.
    #[error("cancelled")]
    Cancelled,
}

impl Failure {
    pub fn file(code: &'static str) -> Self {
        Self::File(code)
    }
}

impl From<std::io::Error> for Failure {
    fn from(err: std::io::Error) -> Self {
        Self::Retry(err.to_string())
    }
}

impl From<run::RunError> for Failure {
    fn from(err: run::RunError) -> Self {
        use run::RunError;
        match err {
            RunError::Start(_) => Self::Retry(err.to_string()),
            // As when memory runs out, maybe for something else.
            RunError::Killed(_) if !err.is_crash() => Self::Retry(err.to_string()),
            RunError::Killed(_)
            | RunError::TimedOut
            | RunError::Failed { .. }
            | RunError::Flooded => {
                tracing::warn!(error = %err, "ffmpeg gave up on an upload");
                Self::File(failure::CONVERT_FAILED)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::run::RunError;

    #[test]
    fn a_file_that_crashes_ffmpeg_is_not_tried_again() {
        // SIGILL, SIGABRT, SIGBUS, SIGFPE, SIGSEGV.
        for signal in [4, 6, 7, 8, 11] {
            assert_eq!(
                Failure::from(RunError::Killed(signal)),
                Failure::File(failure::CONVERT_FAILED),
                "{signal}"
            );
        }
        // The kernel ends the largest when memory runs out: another try may find room.
        assert!(matches!(
            Failure::from(RunError::Killed(9)),
            Failure::Retry(_)
        ));
        assert!(matches!(
            Failure::from(RunError::Start("no such file".into())),
            Failure::Retry(_)
        ));
    }
}
