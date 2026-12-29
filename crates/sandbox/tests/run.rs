//! Running a program and ending all of it, tried with bash.
#![cfg(target_os = "linux")]

use std::time::{Duration, Instant};

use cyex_tv_sandbox::run::{RunError, read_all, run};
use tokio::process::Command;

const TIME: Duration = Duration::from_secs(20);

async fn bash(script: &str, time: Duration) -> Result<String, RunError> {
    let mut command = Command::new("/bin/bash");
    command.args(["-c", script]);
    let out = run(command, Some(b"hello"), time, |out| read_all(out, 1024)).await?;
    Ok(String::from_utf8(out).unwrap())
}

/// Waits until the process `pid` is gone (one that only waits to be reaped is).
async fn ends(pid: &str) -> bool {
    let stat = format!("/proc/{}/stat", pid.trim());
    for _ in 0..100 {
        match std::fs::read_to_string(&stat) {
            Ok(state) if !state.contains(") Z") => {}
            _ => return true,
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    false
}

#[tokio::test]
async fn a_program_gets_the_file_and_gives_its_output() {
    assert_eq!(bash("cat; echo", TIME).await.unwrap(), "hello\n");
    // One that doesn't want the file is fine too.
    assert_eq!(bash("echo done", TIME).await.unwrap(), "done\n");
}

#[tokio::test]
async fn what_a_program_started_ends_with_it() {
    let started = Instant::now();
    // It would also keep the output open.
    let pid = bash("sleep 60 & echo $!", TIME).await.unwrap();
    assert!(started.elapsed() < Duration::from_secs(10));
    assert!(ends(&pid).await, "still running");
}

#[tokio::test]
async fn too_much_time_or_output_ends_it() {
    let started = Instant::now();
    let slow = bash("sleep 60", Duration::from_millis(300)).await;
    assert!(matches!(slow, Err(RunError::TimedOut)), "{slow:?}");
    let endless = bash("while :; do echo and so on; done", TIME).await;
    assert!(matches!(endless, Err(RunError::Flooded)), "{endless:?}");
    assert!(started.elapsed() < Duration::from_secs(10));
}

#[tokio::test]
async fn a_crash_is_told_from_an_end_from_outside() {
    let crashed = bash("ulimit -c 0; kill -SEGV $$", TIME).await.unwrap_err();
    assert!(matches!(crashed, RunError::Killed(11)), "{crashed:?}");
    assert!(crashed.is_crash());
    let ended = bash("kill -KILL $$", TIME).await.unwrap_err();
    assert!(matches!(ended, RunError::Killed(9)), "{ended:?}");
    assert!(!ended.is_crash());
    let gave_up = bash("echo no good >&2; exit 3", TIME).await.unwrap_err();
    assert_eq!(gave_up.to_string(), "exit code 3: no good");
}
