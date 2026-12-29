//! Checking a picture in a process of its own (ADR 0103).
//!
//! Decoding a file can take far more memory or time than its size and its header suggest, and
//! part of the work is done in C (libwebp). So the API doesn't decode uploads itself. It starts
//! its own binary again as `cyex-tv-api check-picture <request>`, hands it the file on stdin and
//! reads the answer from stdout. That process has a cap on its memory and its time, no
//! environment, no files and no network ([`cyex_tv_sandbox::reader`]), and is the first the kernel
//! ends when the container runs out of memory. A file that is too much for it is refused; the API
//! goes on.
//!
//! Linux only: on another system, and in tests, the check runs inside the API
//! ([`crate::check_gate`]).

use std::ffi::OsString;
use std::io::{Read, Write};
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Duration;

use bytes::Bytes;
pub use cyex_tv_media::encode::Sizes;
use cyex_tv_media::encode::check_animated_scales;
use cyex_tv_media::{DOT, Limits, MediaError, Probe, config};
use cyex_tv_sandbox::reader::{self, Budget, Reader};
use cyex_tv_sandbox::run::RunError;
use cyex_tv_shared::error::{ApiError, ApiResult};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

/// The hidden subcommand.
pub const COMMAND: &str = "check-picture";

/// Address space for a check, on top of the frames and the file: the program itself, the
/// decoders' caps ([`cyex_tv_media`]) and stacks.
const MEMORY: u64 = 384 * 1024 * 1024;
/// CPU seconds for reading every frame. The most work the limits allow takes a third of it.
const DECODE_SECONDS: u64 = 30;
/// CPU seconds for making the sizes that must stay animated as well.
const SIZES_SECONDS: u64 = 120;
/// The longest answer: a hash for each of the most frames there may be, and a little more.
const ANSWER_MAX: usize = 4 * 1024 * 1024;

/// What the process is asked: what the file is, or, with `sizes`, whether it fits them.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
struct Request {
    limits: Limits,
    sizes: Option<Sizes>,
}

/// Runs the subcommand with the arguments after its name. Call it before any thread or runtime
/// exists.
pub fn run(args: impl Iterator<Item = OsString>) -> ExitCode {
    reader::enter(args, answer)
}

fn answer(request: Request, file: &mut dyn Read, out: &mut dyn Write) -> std::io::Result<()> {
    let limits = &request.limits;
    let mut bytes = Vec::new();
    // One byte over the cap is enough to refuse it.
    file.take(limits.max_bytes as u64 + 1)
        .read_to_end(&mut bytes)?;
    let said = match request.sizes {
        None => serde_json::to_vec(&cyex_tv_media::probe(&bytes, limits)),
        Some(sizes) => serde_json::to_vec(&check_animated_scales(&bytes, limits, sizes.profile())),
    }?;
    out.write_all(&said)
}

/// Starts the checks.
#[derive(Clone, Debug)]
pub struct Checker {
    reader: Reader,
    /// Address space for a check, on top of the frames and the file.
    memory: u64,
}

impl Checker {
    /// With `program`, the API's own binary.
    pub fn new(program: PathBuf) -> Self {
        Self {
            reader: Reader::new(program, COMMAND, config::environment()),
            memory: MEMORY,
        }
    }

    /// With another cap on memory than [`MEMORY`] (tests).
    pub fn with_memory(mut self, bytes: u64) -> Self {
        self.memory = bytes;
        self
    }

    /// What `file` is ([`cyex_tv_media::probe`]). The outer error is ours, the inner one the
    /// file's.
    pub async fn probe(
        &self,
        file: &Bytes,
        limits: Limits,
    ) -> ApiResult<Result<Probe, MediaError>> {
        self.ask(file, limits, None).await
    }

    /// Whether every size of the animation `file` can be made within its cap
    /// ([`check_animated_scales`]).
    pub async fn animated_sizes(
        &self,
        file: &Bytes,
        limits: Limits,
        sizes: Sizes,
    ) -> ApiResult<Result<(), MediaError>> {
        self.ask(file, limits, Some(sizes)).await
    }

    /// Logs how much of the wall around a check is up and checks one tiny picture, so that a
    /// machine where this can't work shows at start and not as failed uploads.
    pub async fn try_out(&self) {
        if !self.reader.try_out().await {
            return;
        }
        if let Ok(Err(err)) = self.probe(&Bytes::from_static(DOT), Limits::emote()).await {
            tracing::error!(%err, "the picture check doesn't read a plain PNG");
        }
    }

    async fn ask<T: DeserializeOwned>(
        &self,
        file: &Bytes,
        limits: Limits,
        sizes: Option<Sizes>,
    ) -> ApiResult<Result<T, MediaError>> {
        let side = u64::from(limits.max_side);
        let frame = (side * side).min(limits.max_total_pixels) * 4;
        let cpu_seconds = if sizes.is_some() {
            SIZES_SECONDS
        } else {
            DECODE_SECONDS
        };
        let budget = Budget {
            // The CPU limit ends it first unless the machine is busy.
            time: Duration::from_secs(2 * cpu_seconds),
            cpu_seconds,
            memory: self.memory + 2 * frame + limits.max_bytes as u64,
            answer: ANSWER_MAX,
        };
        let failed = |err: &dyn std::fmt::Display| {
            tracing::error!(%err, "checking a picture failed");
            ApiError::unavailable("Uploads aren't available right now.")
        };
        match self
            .reader
            .ask(&Request { limits, sizes }, file, budget)
            .await
        {
            Ok(said) => serde_json::from_slice(&said).map_err(|err| failed(&err)),
            Err(err @ (RunError::Start(_) | RunError::Flooded)) => Err(failed(&err)),
            Err(err) => {
                tracing::warn!(%err, "a picture check gave up");
                Ok(Err(refusal(&err)))
            }
        }
    }
}

/// What a file is told that ended its check.
fn refusal(err: &RunError) -> MediaError {
    match err {
        // SIGABRT (memory it couldn't get) and SIGKILL (the kernel, out of memory).
        RunError::TimedOut | RunError::Killed(6 | 9) => MediaError::too_much(),
        err => MediaError::Invalid(format!("the check ended: {err}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_test_picture_is_one() {
        let probe = cyex_tv_media::probe(DOT, &Limits::emote()).unwrap();
        assert_eq!((probe.width, probe.height, probe.frames), (1, 1, 1));
    }

    #[test]
    fn an_answer_reads_back_as_it_was_given() {
        let probe = cyex_tv_media::probe(DOT, &Limits::emote());
        let sent = serde_json::to_vec(&probe).unwrap();
        let read: Result<Probe, MediaError> = serde_json::from_slice(&sent).unwrap();
        let (probe, read) = (probe.unwrap(), read.unwrap());
        assert_eq!(read.format, probe.format);
        assert_eq!(read.frame_hashes, probe.frame_hashes);
        assert_eq!(read.pixel_hash, probe.pixel_hash);

        let err = cyex_tv_media::probe(b"<svg/>", &Limits::emote()).unwrap_err();
        let sent = serde_json::to_vec(&Err::<(), _>(err.clone())).unwrap();
        let read: Result<(), MediaError> = serde_json::from_slice(&sent).unwrap();
        assert_eq!(read, Err(err));
    }
}
