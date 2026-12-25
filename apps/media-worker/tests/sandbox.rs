//! The wall around ffmpeg, tried with ordinary programs in its place.
#![cfg(target_os = "linux")]

mod common;

use std::path::{Path, PathBuf};
use std::time::Duration;

use cyex_tv_media_worker::run::{Budget, RunError, Tools, run};
use cyex_tv_media_worker::sandbox::Limits;

const BUDGET: Budget = Budget {
    wall: Duration::from_secs(20),
    limits: Limits {
        cpu_seconds: 10,
        memory: 1 << 30,
        file_size: 1 << 20,
    },
};

fn tools() -> Tools {
    Tools {
        ffmpeg: PathBuf::new(),
        ffprobe: PathBuf::new(),
        sandbox: Some(PathBuf::from(env!("CARGO_BIN_EXE_cyex-tv-media-worker"))),
    }
}

async fn bash(folder: &Path, script: &str, budget: Budget) -> Result<String, RunError> {
    let args = ["-c", script].map(str::to_owned);
    run(
        &tools(),
        Path::new("/bin/bash"),
        folder,
        &args,
        budget,
        None,
    )
    .await
    .map(|out| String::from_utf8(out).unwrap())
}

#[tokio::test]
async fn a_program_gets_an_empty_environment_and_its_folder() {
    let folder = common::folder();
    std::fs::write(folder.path().join("input"), "hello").unwrap();
    let out = bash(
        folder.path(),
        "/usr/bin/env; cat input; echo made > out",
        BUDGET,
    )
    .await
    .unwrap();
    // bash itself sets three.
    for line in out.lines() {
        assert!(
            ["PWD=", "SHLVL=", "_=", "hello"]
                .iter()
                .any(|s| line.starts_with(s)),
            "{line}"
        );
    }
    assert_eq!(std::fs::read(folder.path().join("out")).unwrap(), b"made\n");
}

#[tokio::test]
async fn no_socket_can_be_opened() {
    let folder = common::folder();
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let connect = format!("exec 3<>/dev/tcp/127.0.0.1/{port}");
    // Reachable without the sandbox, so the refusal below is the sandbox's.
    let plain = std::process::Command::new("/bin/bash")
        .args(["-c", &connect])
        .status();
    assert!(plain.unwrap().success());
    match bash(folder.path(), &connect, BUDGET).await {
        Err(RunError::Failed { stderr, .. }) => {
            assert!(stderr.contains("Permission denied"), "{stderr}");
        }
        other => panic!("{other:?}"),
    }
}

#[tokio::test]
async fn other_files_and_processes_are_out_of_reach() {
    let (folder, other) = (common::folder(), common::folder());
    let secret = other.path().join("secret");
    std::fs::write(&secret, "secret").unwrap();
    let own = std::process::id();
    for script in [
        format!("cat {}", secret.display()),
        format!("echo x > {}", other.path().join("new").display()),
        "cat /etc/passwd".to_owned(),
        format!("cat /proc/{own}/environ"),
        format!("kill -0 {own}"),
    ] {
        let out = bash(folder.path(), &script, BUDGET).await;
        assert!(
            matches!(out, Err(RunError::Failed { .. })),
            "{script}: {out:?}"
        );
    }
    assert!(!other.path().join("new").exists());
}

#[tokio::test]
async fn only_ordinary_files_can_be_made() {
    let folder = common::folder();
    for script in ["ln -s /etc/passwd made", "mkfifo made"] {
        let out = bash(folder.path(), script, BUDGET).await;
        assert!(
            matches!(out, Err(RunError::Failed { .. })),
            "{script}: {out:?}"
        );
        assert!(folder.path().join("made").symlink_metadata().is_err());
    }
}

#[tokio::test]
async fn time_memory_and_file_size_are_limited() {
    let folder = common::folder();
    let mut budget = BUDGET;
    budget.limits.cpu_seconds = 1;
    let out = bash(folder.path(), "while :; do :; done", budget).await;
    assert!(matches!(out, Err(RunError::TimedOut)), "{out:?}");

    budget = BUDGET;
    budget.wall = Duration::from_millis(300);
    let started = std::time::Instant::now();
    let out = bash(folder.path(), "sleep 20", budget).await;
    assert!(matches!(out, Err(RunError::TimedOut)), "{out:?}");
    assert!(started.elapsed() < Duration::from_secs(5));

    budget = BUDGET;
    budget.limits.memory = 100 << 20;
    let out = bash(
        folder.path(),
        "head -c 300M /dev/zero | tail -c 300M > /dev/null",
        budget,
    )
    .await;
    assert!(out.is_err(), "{out:?}");

    let out = bash(
        folder.path(),
        "head -c 5M /usr/bin/bash /usr/bin/bash /usr/bin/bash > big",
        BUDGET,
    )
    .await;
    assert!(out.is_err(), "{out:?}");
    let size = std::fs::metadata(folder.path().join("big")).unwrap().len();
    assert!(size <= 1 << 20, "{size}");
}

#[tokio::test]
async fn a_program_that_is_no_longer_waited_for_is_killed() {
    let folder = common::folder();
    let script = "echo $$ > pid; exec sleep 30";
    let work = bash(folder.path(), script, BUDGET);
    let _ = tokio::time::timeout(Duration::from_millis(700), work).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    let pid = std::fs::read_to_string(folder.path().join("pid")).unwrap();
    let state = std::fs::read_to_string(format!("/proc/{}/stat", pid.trim()));
    assert!(
        state.is_err() || state.unwrap().contains(") Z"),
        "still running"
    );
}

#[tokio::test]
async fn a_program_that_is_not_there_is_our_fault() {
    let folder = common::folder();
    let out = run(
        &tools(),
        Path::new("/nope"),
        folder.path(),
        &[],
        BUDGET,
        None,
    )
    .await;
    assert!(matches!(out, Err(RunError::Start(_))), "{out:?}");
}
