//! Running ffmpeg and ffprobe on a file nobody vouches for: no shell, an empty environment, no
//! stdin, the job's folder as the working folder (so every file has a fixed relative name), a
//! time limit, and the program killed when the caller stops waiting. On Linux inside
//! [`crate::sandbox`].

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::Duration;

pub use cyex_tv_sandbox::run::RunError;
use tokio::io::{AsyncRead, AsyncReadExt};
use tokio::process::Command;
use tokio::sync::watch;

use crate::sandbox;

/// The most output kept of a program that answers on stdout (ffprobe).
const MAX_STDOUT: usize = 4 * 1024 * 1024;

/// The programs, by absolute path.
#[derive(Clone, Debug)]
pub struct Tools {
    pub ffmpeg: PathBuf,
    pub ffprobe: PathBuf,
    /// This service's own binary, which puts up the sandbox. `None` outside Linux.
    pub sandbox: Option<PathBuf>,
}

/// What one run may use.
#[derive(Clone, Copy, Debug)]
pub struct Budget {
    pub wall: Duration,
    pub limits: sandbox::Limits,
}

/// Runs `program` in `folder` and returns its stdout. With `progress`, stdout is read as
/// ffmpeg's `-progress` instead, and the milliseconds of output made so far are sent there.
pub async fn run(
    tools: &Tools,
    program: &Path,
    folder: &Path,
    args: &[String],
    budget: Budget,
    progress: Option<&watch::Sender<u64>>,
) -> Result<Vec<u8>, RunError> {
    let mut command = match &tools.sandbox {
        Some(own) => {
            let l = budget.limits;
            let mut command = Command::new(own);
            command
                .arg(sandbox::COMMAND)
                .args([l.cpu_seconds, l.memory, l.file_size].map(|n| n.to_string()))
                .args([folder.as_os_str(), program.as_os_str()]);
            command
        }
        None => Command::new(program),
    };
    command.args(args).current_dir(folder).env_clear();
    if cfg!(windows) {
        // Windows programs don't start without it.
        let root = std::env::var_os("SystemRoot").unwrap_or_else(|| OsString::from("C:\\Windows"));
        command.env("SystemRoot", root);
    }
    cyex_tv_sandbox::run::run(command, None, budget.wall, |stdout| {
        read_stdout(stdout, progress)
    })
    .await
}

async fn read_stdout(
    mut from: impl AsyncRead + Unpin,
    progress: Option<&watch::Sender<u64>>,
) -> Result<Vec<u8>, RunError> {
    let mut kept = Vec::new();
    let mut chunk = vec![0; 16 * 1024];
    loop {
        let n = match from.read(&mut chunk).await {
            Ok(0) | Err(_) => return Ok(kept),
            Ok(n) => n,
        };
        kept.extend_from_slice(&chunk[..n]);
        if let Some(progress) = progress {
            // Whole lines only; the rest waits for the next read.
            if let Some(end) = kept.iter().rposition(|&b| b == b'\n') {
                if let Some(ms) = out_time_ms(&kept[..end]) {
                    progress.send_replace(ms);
                }
                kept.drain(..=end);
            }
        }
        if kept.len() > MAX_STDOUT {
            return Err(RunError::Flooded);
        }
    }
}

/// The last `out_time_us=` in a piece of `-progress` output.
fn out_time_ms(text: &[u8]) -> Option<u64> {
    std::str::from_utf8(text)
        .ok()?
        .lines()
        .rev()
        .find_map(|line| line.trim().strip_prefix("out_time_us="))
        .and_then(|us| us.parse::<u64>().ok())
        .map(|us| us / 1000)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn progress_is_the_last_time_reported() {
        let text = b"frame=1\nout_time_us=500000\nprogress=continue\nout_time_us=1500000\nspeed=2x";
        assert_eq!(out_time_ms(text), Some(1500));
        assert_eq!(out_time_ms(b"out_time_us=N/A\nframe=0"), None);
        assert_eq!(out_time_ms(b"out_time_us=-33000"), None);
    }

    #[tokio::test]
    async fn output_without_end_is_refused() {
        let endless = tokio::io::repeat(b'x');
        assert!(matches!(
            read_stdout(endless, None).await,
            Err(RunError::Flooded)
        ));
        let (tx, _rx) = watch::channel(0);
        let endless = tokio::io::repeat(b'x');
        assert!(matches!(
            read_stdout(endless, Some(&tx)).await,
            Err(RunError::Flooded)
        ));
    }
}
