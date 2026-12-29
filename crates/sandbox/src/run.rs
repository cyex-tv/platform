//! Running a program that reads a file nobody vouches for: for a limited time, its output read as it
//! comes, and nothing left of it, or of what it started, once it is over or nobody waits for it any
//! more.

use std::process::Stdio;
use std::time::Duration;

use tokio::io::{AsyncRead, AsyncReadExt, AsyncWriteExt};
use tokio::process::{ChildStdout, Command};

/// The exit code of a program of ours that couldn't put up its wall: it never looked at the file.
pub const EXIT_NOT_CONFINED: u8 = 97;
/// How much of the end of stderr goes into the log.
const MAX_STDERR: usize = 2048;

/// Why a program gave no answer.
#[derive(Debug, thiserror::Error)]
pub enum RunError {
    /// The program couldn't be started or confined: our fault, not the file's.
    #[error("starting the program failed: {0}")]
    Start(String),
    /// Ended by a signal, as when memory runs out.
    #[error("killed by signal {0}")]
    Killed(i32),
    #[error("took too long")]
    TimedOut,
    /// It gave up on the file.
    #[error("exit code {code}: {stderr}")]
    Failed { code: i32, stderr: String },
    #[error("wrote too much output")]
    Flooded,
}

impl RunError {
    /// Whether it crashed (SIGILL, SIGABRT, SIGBUS, SIGFPE, SIGSEGV): the same file would crash it
    /// again.
    pub fn is_crash(&self) -> bool {
        matches!(self, Self::Killed(4 | 6 | 7 | 8 | 11))
    }
}

/// Ends a program and all it started: nothing behind the wall can leave its process group.
#[cfg(target_os = "linux")]
struct Group(Option<rustix::process::Pid>);

#[cfg(target_os = "linux")]
impl Drop for Group {
    fn drop(&mut self) {
        if let Some(group) = self.0 {
            // An error means that nothing is left.
            let _ = rustix::process::kill_process_group(group, rustix::process::Signal::KILL);
        }
    }
}

/// Runs `command` for at most `time`, with `file` on its stdin (`None`: nothing there), and returns
/// what `hear` made of its stdout. An error from `hear` ends the program at once.
pub async fn run<T, Heard>(
    mut command: Command,
    file: Option<&[u8]>,
    time: Duration,
    hear: impl FnOnce(ChildStdout) -> Heard,
) -> Result<T, RunError>
where
    Heard: Future<Output = Result<T, RunError>>,
{
    command
        .stdin(if file.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    #[cfg(target_os = "linux")]
    command.process_group(0);
    let mut child = command
        .spawn()
        .map_err(|err| RunError::Start(err.to_string()))?;
    #[cfg(target_os = "linux")]
    let group = Group(
        child
            .id()
            .and_then(|id| i32::try_from(id).ok())
            .and_then(rustix::process::Pid::from_raw),
    );
    let stdin = child.stdin.take();
    let (Some(stdout), Some(stderr)) = (child.stdout.take(), child.stderr.take()) else {
        return Err(RunError::Start("no pipes".to_owned()));
    };
    let work = async {
        // The program may end before it has read everything; how it ended says why.
        let send = async {
            if let (Some(mut stdin), Some(file)) = (stdin, file) {
                let _ = stdin.write_all(file).await;
            }
            Ok::<(), RunError>(())
        };
        let end = async {
            let status = child.wait().await;
            // What it started ends with it, and doesn't keep the pipes open.
            #[cfg(target_os = "linux")]
            drop(group);
            status.map_err(|err| RunError::Start(err.to_string()))
        };
        tokio::try_join!(send, hear(stdout), read_tail(stderr), end)
    };
    let done = tokio::time::timeout(time, work)
        .await
        .unwrap_or(Err(RunError::TimedOut));
    let ((), heard, stderr, status) = match done {
        Ok(done) => done,
        Err(err) => {
            let _ = child.kill().await;
            return Err(err);
        }
    };
    if status.success() {
        return Ok(heard);
    }
    #[cfg(unix)]
    if let Some(signal) = std::os::unix::process::ExitStatusExt::signal(&status) {
        // SIGXCPU: the CPU time is used up.
        if signal == 24 {
            return Err(RunError::TimedOut);
        }
        tracing::warn!(signal, %stderr, "a program was ended by a signal");
        return Err(RunError::Killed(signal));
    }
    let code = status.code().unwrap_or(-1);
    if code == i32::from(EXIT_NOT_CONFINED) {
        return Err(RunError::Start(stderr));
    }
    Err(RunError::Failed { code, stderr })
}

/// All of a program's output, `most` bytes at most.
pub async fn read_all(from: impl AsyncRead + Unpin, most: usize) -> Result<Vec<u8>, RunError> {
    let mut kept = Vec::new();
    // Output that can't be read is cut short, and how the program ended says why.
    let _ = from.take(most as u64 + 1).read_to_end(&mut kept).await;
    if kept.len() > most {
        return Err(RunError::Flooded);
    }
    Ok(kept)
}

async fn read_tail(mut from: impl AsyncRead + Unpin) -> Result<String, RunError> {
    let mut kept = Vec::new();
    let mut chunk = [0; 4096];
    loop {
        match from.read(&mut chunk).await {
            Ok(0) | Err(_) => break,
            Ok(n) => kept.extend_from_slice(&chunk[..n]),
        }
        if kept.len() > MAX_STDERR {
            kept.drain(..kept.len() - MAX_STDERR);
        }
    }
    Ok(String::from_utf8_lossy(&kept).trim().to_owned())
}
