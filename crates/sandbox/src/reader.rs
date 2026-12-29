//! A process that reads one file a stranger made and does nothing else (ADR 0103): a service's own
//! binary, started again with a hidden subcommand. What it is asked is its argument, the file comes
//! in on stdin and the answer goes out on stdout. It puts up the wall ([`confine_alone`]) before it
//! looks at the file, and of the service's environment it gets only the variables named: the rest
//! holds the keys.

use std::ffi::OsString;
use std::io::{self, Read, Write};
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Duration;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use tokio::process::Command;

use crate::run::{EXIT_NOT_CONFINED, RunError, read_all, run};
use crate::{FileWall, Limits, confine_alone};

/// What the process may use for one question.
#[derive(Clone, Copy, Debug)]
pub struct Budget {
    pub time: Duration,
    pub cpu_seconds: u64,
    /// Address space, in bytes.
    pub memory: u64,
    /// The longest answer, in bytes.
    pub answer: usize,
}

/// The process's argument.
#[derive(Serialize, Deserialize)]
struct Start<Q> {
    cpu_seconds: u64,
    memory: u64,
    /// `None`: only how much of the wall around files is up.
    question: Option<Q>,
}

/// The process's side: puts up the wall and has `answer` read the file and write the answer. Takes
/// the arguments after the subcommand's name. Call it before any thread or runtime exists.
pub fn enter<Q: DeserializeOwned>(
    mut args: impl Iterator<Item = OsString>,
    answer: impl FnOnce(Q, &mut dyn Read, &mut dyn Write) -> io::Result<()>,
) -> ExitCode {
    let start = args
        .next()
        .and_then(|arg| serde_json::from_str::<Start<Q>>(arg.to_str()?).ok());
    let Some(start) = start else {
        eprintln!("no question");
        return ExitCode::FAILURE;
    };
    let limits = Limits {
        cpu_seconds: start.cpu_seconds,
        memory: start.memory,
        file_size: 0,
    };
    let wall = match confine_alone(limits) {
        Ok(wall) => wall,
        Err(err) => {
            eprintln!("{err}");
            return ExitCode::from(EXIT_NOT_CONFINED);
        }
    };
    let mut out = io::stdout().lock();
    let done = match start.question {
        Some(question) => answer(question, &mut io::stdin().lock(), &mut out),
        None => serde_json::to_writer(&mut out, &wall).map_err(io::Error::from),
    };
    match done.and_then(|()| out.flush()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("{err}");
            ExitCode::FAILURE
        }
    }
}

/// The service's side: starts the processes.
#[derive(Clone, Debug)]
pub struct Reader {
    /// The service's own binary.
    program: PathBuf,
    /// The hidden subcommand.
    command: &'static str,
    /// All of its environment.
    variables: Vec<(OsString, OsString)>,
}

impl Reader {
    pub fn new(
        program: PathBuf,
        command: &'static str,
        variables: impl IntoIterator<Item = (OsString, OsString)>,
    ) -> Self {
        Self {
            program,
            command,
            variables: variables.into_iter().collect(),
        }
    }

    /// Hands a new process `file` and returns its answer to `question`.
    pub async fn ask<Q: Serialize>(
        &self,
        question: &Q,
        file: &[u8],
        budget: Budget,
    ) -> Result<Vec<u8>, RunError> {
        self.start(Some(question), file, budget).await
    }

    /// How much of the wall around files is up when a process looks at its file.
    pub async fn wall(&self) -> Result<FileWall, RunError> {
        let budget = Budget {
            time: Duration::from_secs(30),
            cpu_seconds: 10,
            memory: 1 << 30,
            answer: 64,
        };
        let answer = self.start::<()>(None, &[], budget).await?;
        serde_json::from_slice(&answer).map_err(|err| RunError::Start(err.to_string()))
    }

    /// Starts one process and logs how much of its wall is up. False when it doesn't start or
    /// can't confine itself. For a service's start, so that such a machine shows there and not as
    /// failed files.
    pub async fn try_out(&self) -> bool {
        let command = self.command;
        match self.wall().await {
            Ok(FileWall::Full) => {
                tracing::info!(command, "pictures are read in processes that see no files");
            }
            Ok(FileWall::Partial) => tracing::warn!(
                command,
                "this kernel's Landlock leaves the processes that read pictures some ways to change files"
            ),
            Ok(FileWall::Missing) => tracing::error!(
                command,
                "this kernel has no Landlock: the processes that read pictures see this user's files"
            ),
            Err(err) => {
                tracing::error!(command, %err, "the processes that read pictures don't start");
                return false;
            }
        }
        true
    }

    async fn start<Q: Serialize>(
        &self,
        question: Option<&Q>,
        file: &[u8],
        budget: Budget,
    ) -> Result<Vec<u8>, RunError> {
        let start = serde_json::to_string(&Start {
            cpu_seconds: budget.cpu_seconds,
            memory: budget.memory,
            question,
        })
        .map_err(|err| RunError::Start(err.to_string()))?;
        let mut command = Command::new(&self.program);
        command
            .arg(self.command)
            .arg(start)
            .env_clear()
            .envs(self.variables.iter().cloned())
            // One arena: glibc sets aside 64 MB of address space for each thread's own.
            .env("MALLOC_ARENA_MAX", "1");
        run(command, Some(file), budget.time, |stdout| {
            read_all(stdout, budget.answer)
        })
        .await
    }
}
