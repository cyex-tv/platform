//! Making a picture's files in a process of its own (ADR 0103).
//!
//! The originals are strangers' files and part of the decoding is done in C (libwebp), while the
//! worker holds the database's address and the keys of the storage, the payment providers,
//! Cloudflare and Discord. So it doesn't decode them itself: it starts its own binary again as
//! `cyex-tv-worker make-picture <request>` ([`cyex_tv_sandbox::reader`]), hands it the original on
//! stdin and reads the files made from stdout. A job that is given up takes its process with it.
//!
//! The answer is the length of its head (four bytes, little-endian), the head as JSON and then the
//! files, one after another. The head says what each file is and how long, or why there are none.
//! An answer that doesn't add up is a failed try.
//!
//! Linux only: on another system, and in tests, the files are made inside the worker.

use std::ffi::OsString;
use std::io::{self, Read, Write};
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::OnceLock;
use std::sync::atomic::AtomicBool;

use bytes::Bytes;
use cyex_tv_media::encode::{self, Encoded, Kind, Profile, Sizes, Variant};
use cyex_tv_media::{DOT, Format, Limits, MediaError, config, paint_avif, sniff};
use cyex_tv_sandbox::reader::{self, Budget, Reader};
use cyex_tv_sandbox::run::RunError;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::{CancelOnDrop, JobError, media_failure};

/// The hidden subcommand.
pub const COMMAND: &str = "make-picture";

/// Address space for a picture's files: as much as the container has memory. Some 70 MB of it are
/// never really used, which is what the worker itself needs. The largest animated paint the rules
/// allow comes to about 930 MB (ADR 0103).
const MEMORY: u64 = 1024 * 1024 * 1024;
/// Address space for a paint's larger AVIF sizes, made beside the other pictures. The largest
/// upload they are made of comes to about 550 MB.
const LARGER_AVIF_MEMORY: u64 = 640 * 1024 * 1024;
/// The head and all files of a picture together. The largest animations come to about half of it.
const ANSWER_MAX: usize = 128 * 1024 * 1024;
/// The longest head.
const HEAD_MAX: usize = 64 * 1024;

/// What is made of a picture.
#[derive(Clone, Debug, Serialize, Deserialize)]
enum Work {
    /// Every file at these sizes ([`encode::transcode_with`]).
    Files(Sizes),
    /// The larger AVIF sizes of an animated paint, by their stems ([`paint_avif::make`]).
    LargerAvif(Vec<String>),
}

impl Work {
    /// The names its files may have.
    fn names(&self) -> Vec<String> {
        match self {
            Self::Files(sizes) => sizes.profile().all_names(),
            Self::LargerAvif(stems) => stems.iter().map(|stem| format!("{stem}.avif")).collect(),
        }
    }
}

/// What the process is asked.
#[derive(Clone, Debug, Serialize, Deserialize)]
struct Request {
    limits: Limits,
    work: Work,
}

/// What a work makes: files, and what is known about them.
trait Made: Serialize + DeserializeOwned {
    fn files(&mut self) -> Vec<&mut Variant>;
}

impl Made for Encoded {
    fn files(&mut self) -> Vec<&mut Variant> {
        self.webp.iter_mut().chain(&mut self.avif).collect()
    }
}

impl Made for Vec<Variant> {
    fn files(&mut self) -> Vec<&mut Variant> {
        self.iter_mut().collect()
    }
}

/// The start of an answer: what was made, without the bytes, and how many there are of each file.
#[derive(Serialize, Deserialize)]
struct Head<T> {
    made: T,
    lengths: Vec<usize>,
}

/// Runs the subcommand with the arguments after its name. Call it before any thread or runtime
/// exists.
pub fn run(args: impl Iterator<Item = OsString>) -> ExitCode {
    reader::enter(args, answer)
}

fn answer(request: Request, file: &mut dyn Read, out: &mut dyn Write) -> io::Result<()> {
    let limits = &request.limits;
    let mut original = Vec::new();
    // One byte over the cap is enough to refuse it.
    file.take(limits.max_bytes as u64 + 1)
        .read_to_end(&mut original)?;
    match request.work {
        Work::Files(sizes) => say(
            out,
            encode::transcode_with(&original, limits, sizes.profile()),
        ),
        Work::LargerAvif(stems) => {
            let stems: Vec<&str> = stems.iter().map(String::as_str).collect();
            // Ended from outside, never asked to stop.
            let cancel = AtomicBool::new(false);
            say(
                out,
                paint_avif::make(&original, limits, Profile::paint(), &stems, &cancel),
            )
        }
    }
}

/// Writes what was made, or why nothing was.
fn say<T: Made>(out: &mut dyn Write, made: Result<T, MediaError>) -> io::Result<()> {
    let mut files: Vec<Vec<u8>> = Vec::new();
    let head = made.map(|mut made| {
        files.extend(
            made.files()
                .into_iter()
                .map(|v| std::mem::take(&mut v.bytes)),
        );
        let lengths = files.iter().map(Vec::len).collect();
        Head { made, lengths }
    });
    let head = serde_json::to_vec(&head)?;
    let length = u32::try_from(head.len()).map_err(io::Error::other)?;
    out.write_all(&length.to_le_bytes())?;
    out.write_all(&head)?;
    files.iter().try_for_each(|file| out.write_all(file))
}

/// Reads an answer: only the files in `names`, each at most once and of the type its name says. The
/// outer error is a process that said something else, the inner one the picture's.
fn hear<T: Made>(answer: &[u8], mut names: Vec<String>) -> Result<Result<T, MediaError>, String> {
    let cut_short = || "the answer is cut short".to_owned();
    let (length, answer) = answer.split_first_chunk::<4>().ok_or_else(cut_short)?;
    let length = u32::from_le_bytes(*length) as usize;
    if length > HEAD_MAX {
        return Err(format!("a head of {length} bytes"));
    }
    let (head, mut answer) = answer.split_at_checked(length).ok_or_else(cut_short)?;
    let head: Result<Head<T>, MediaError> =
        serde_json::from_slice(head).map_err(|err| err.to_string())?;
    let made = match head {
        Ok(Head { mut made, lengths }) => {
            let files = made.files();
            if files.len() != lengths.len() {
                return Err("not a length for each file".to_owned());
            }
            for (file, length) in files.into_iter().zip(lengths) {
                let (bytes, rest) = answer.split_at_checked(length).ok_or_else(cut_short)?;
                answer = rest;
                let asked = names.iter().position(|name| *name == file.name);
                names.swap_remove(asked.ok_or("a file nobody asked for")?);
                let format = match file.kind {
                    Kind::Webp => Format::Webp,
                    Kind::Avif => Format::Avif,
                };
                if !file.name.ends_with(file.kind.extension()) || sniff(bytes) != Some(format) {
                    return Err("a file of another type than it says".to_owned());
                }
                file.bytes = bytes.to_vec();
            }
            Ok(made)
        }
        Err(err) => Err(err),
    };
    if !answer.is_empty() {
        return Err("more than it says".to_owned());
    }
    Ok(made)
}

/// Starts the processes.
#[derive(Clone, Debug)]
pub struct Maker {
    reader: Reader,
    /// How many the container has.
    cores: u64,
    /// Instead of [`MEMORY`] (tests).
    memory: Option<u64>,
}

impl Maker {
    /// With `program`, the worker's own binary.
    pub fn new(program: PathBuf) -> Self {
        let cores = std::thread::available_parallelism().map_or(1, usize::from);
        // Behind the wall the process can't read what the container has.
        let threads = (
            OsString::from(encode::THREADS),
            OsString::from(cores.to_string()),
        );
        Self {
            reader: Reader::new(program, COMMAND, config::environment().chain([threads])),
            cores: cores as u64,
            memory: None,
        }
    }

    /// With another cap on memory (tests).
    pub fn with_memory(mut self, bytes: u64) -> Self {
        self.memory = Some(bytes);
        self
    }

    /// Every file of the picture `file` at `sizes`.
    pub async fn files(
        &self,
        file: &[u8],
        limits: Limits,
        sizes: Sizes,
    ) -> Result<Encoded, JobError> {
        self.make(file, limits, Work::Files(sizes)).await
    }

    /// The animated paint `file` as AVIF at the sizes `stems`.
    pub async fn larger_avif(
        &self,
        file: &[u8],
        limits: Limits,
        stems: &[&str],
    ) -> Result<Vec<Variant>, JobError> {
        let stems = stems.iter().map(|&stem| stem.to_owned()).collect();
        self.make(file, limits, Work::LargerAvif(stems)).await
    }

    /// Logs how much of the wall around the processes is up and makes one tiny picture, so that a
    /// machine where this can't work shows at start and not as failed pictures.
    pub async fn try_out(&self) {
        if self.reader.try_out().await
            && let Err(err) = self.files(DOT, Limits::emote(), Sizes::Emote).await
        {
            tracing::error!(%err, "the process that makes pictures can't make a plain one");
        }
    }

    async fn make<T: Made>(&self, file: &[u8], limits: Limits, work: Work) -> Result<T, JobError> {
        // The job's own time limit, which ends the process a little sooner.
        let (time, memory) = match work {
            Work::Files(_) => (crate::Limits::default().timeout, MEMORY),
            Work::LargerAvif(_) => (crate::paint_avif::LIMITS.timeout, LARGER_AVIF_MEMORY),
        };
        let budget = Budget {
            time,
            // More than all cores can do in that time: only for a process nobody ends.
            cpu_seconds: time.as_secs() * (self.cores + 1),
            memory: self.memory.unwrap_or(memory),
            answer: ANSWER_MAX,
        };
        let names = work.names();
        let answer = self
            .reader
            .ask(&Request { limits, work }, file, budget)
            .await
            .map_err(gave_up)?;
        hear(&answer, names)
            .map_err(|err| {
                tracing::error!(%err, "the process that makes pictures answered something else");
                JobError::Retry(format!("making the files: {err}"))
            })?
            .map_err(media_failure)
    }
}

/// How a job ends whose process gave no answer.
fn gave_up(err: RunError) -> JobError {
    if err.is_crash() {
        tracing::warn!(%err, "a picture ended the process making its files");
        return JobError::Permanent(MediaError::too_much().to_string());
    }
    // Not started, or out of the container's memory, maybe for what ran beside it.
    JobError::Retry(format!("making the files: {err}"))
}

static MAKER: OnceLock<Maker> = OnceLock::new();

/// Has the jobs make pictures in processes that `maker` starts. For the worker's start, before any
/// job runs.
pub fn use_maker(maker: Maker) {
    let _ = MAKER.set(maker);
}

/// Every file of the picture `file` at `sizes`.
pub async fn files(file: Bytes, limits: Limits, sizes: Sizes) -> Result<Encoded, JobError> {
    match MAKER.get() {
        Some(maker) => maker.files(&file, limits, sizes).await,
        None => {
            here(move |cancel| {
                encode::transcode_cancellable(&file, &limits, sizes.profile(), cancel)
            })
            .await
        }
    }
}

/// The animated paint `file` as AVIF at the sizes `stems`.
pub async fn larger_avif(
    file: Bytes,
    limits: Limits,
    stems: Vec<&'static str>,
) -> Result<Vec<Variant>, JobError> {
    match MAKER.get() {
        Some(maker) => maker.larger_avif(&file, limits, &stems).await,
        None => {
            here(move |cancel| paint_avif::make(&file, &limits, Profile::paint(), &stems, cancel))
                .await
        }
    }
}

/// Runs `make` on a thread of the worker.
async fn here<T: Send + 'static>(
    make: impl FnOnce(&AtomicBool) -> Result<T, MediaError> + Send + 'static,
) -> Result<T, JobError> {
    // The guard sets the flag if the time limit drops this future, so the thread stops too.
    let cancel = CancelOnDrop::default();
    let flag = cancel.flag();
    let made = tokio::task::spawn_blocking(move || make(&flag))
        .await
        .map_err(|err| JobError::Retry(err.to_string()))?;
    drop(cancel);
    made.map_err(media_failure)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn made() -> Encoded {
        encode::transcode_with(DOT, &Limits::emote(), &Profile::EMOTE).unwrap()
    }

    fn said(made: Result<Encoded, MediaError>) -> Vec<u8> {
        let mut out = Vec::new();
        say(&mut out, made).unwrap();
        out
    }

    fn heard(answer: &[u8]) -> Result<Result<Encoded, MediaError>, String> {
        hear(answer, Work::Files(Sizes::Emote).names())
    }

    #[test]
    fn an_answer_reads_back_as_it_was_given() {
        let made = made();
        assert!(made.webp.iter().all(|file| !file.bytes.is_empty()));
        let read = heard(&said(Ok(made.clone()))).unwrap().unwrap();
        assert_eq!((read.webp, read.avif), (made.webp, made.avif));
        assert_eq!(
            (read.canvas, read.frames, read.animated),
            (made.canvas, made.frames, made.animated)
        );
        let refused = heard(&said(Err(MediaError::too_much()))).unwrap();
        assert_eq!(refused.unwrap_err(), MediaError::too_much());
    }

    #[test]
    fn an_answer_that_does_not_add_up_is_not_taken() {
        let good = said(Ok(made()));
        for end in [0, 3, 4, 100, good.len() - 1] {
            assert!(heard(&good[..end]).is_err(), "{end}");
        }
        let longer = [good.as_slice(), b"x"].concat();
        assert!(heard(&longer).is_err());
        let head = u32::try_from(HEAD_MAX + 1).unwrap().to_le_bytes();
        let mut spaces = said(Err(MediaError::Cancelled)).split_off(4);
        spaces.resize(HEAD_MAX + 1, b' ');
        assert!(heard(&[head.as_slice(), &spaces].concat()).is_err());

        type Change = fn(&mut Encoded);
        let changes: [(&str, Change); 4] = [
            ("another place", |m| m.webp[0].name = "../1x.webp".into()),
            ("twice", |m| m.webp[1].name = m.webp[0].name.clone()),
            ("no picture", |m| m.webp[0].bytes = b"<svg/>".to_vec()),
            ("another type", |m| m.webp[0].name = "1x.avif".into()),
        ];
        for (what, change) in changes {
            let mut made = made();
            change(&mut made);
            assert!(heard(&said(Ok(made))).is_err(), "{what}");
        }
    }

    #[test]
    fn only_a_crash_is_the_files_fault() {
        for signal in [4, 6, 7, 8, 11] {
            let failure = gave_up(RunError::Killed(signal));
            assert!(matches!(failure, JobError::Permanent(_)), "{signal}");
        }
        for err in [
            RunError::Killed(9),
            RunError::Start("not there".into()),
            RunError::TimedOut,
            RunError::Flooded,
            RunError::Failed {
                code: 101,
                stderr: "panicked".into(),
            },
        ] {
            let what = err.to_string();
            assert!(matches!(gave_up(err), JobError::Retry(_)), "{what}");
        }
    }
}
