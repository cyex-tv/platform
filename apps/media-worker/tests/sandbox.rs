//! The wall around ffmpeg, tried with ordinary programs in its place.
#![cfg(target_os = "linux")]

mod common;

use std::path::{Path, PathBuf};
use std::time::Duration;

use cyex_tv_media_worker::probe::probe;
use cyex_tv_media_worker::run::{Budget, RunError, Tools, run};
use cyex_tv_media_worker::sandbox::Limits;
use cyex_tv_media_worker::sniff::Format;
use cyex_tv_media_worker::{Failure, INPUT};
use cyex_tv_shared::offline_screens::failure;
use image::ImageFormat;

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
async fn a_pictures_header_is_read_behind_the_wall() {
    let folder = common::folder();
    let input = folder.path().join(INPUT);
    let no_wall = Tools {
        sandbox: Some(PathBuf::from("/nowhere/cyex-tv-media-worker")),
        ..tools()
    };
    for (kind, format) in [
        (ImageFormat::Png, Format::Png),
        (ImageFormat::Jpeg, Format::Jpeg),
        (ImageFormat::WebP, Format::WebP),
    ] {
        image::RgbImage::new(10, 10)
            .save_with_format(&input, kind)
            .unwrap();
        let read = probe(&tools(), folder.path(), format).await;
        assert_eq!(read, Err(Failure::File(failure::TOO_SMALL)), "{kind:?}");
        // Without the sandbox's binary nothing looks at the file.
        let read = probe(&no_wall, folder.path(), format).await;
        assert!(matches!(read, Err(Failure::Retry(_))), "{kind:?}: {read:?}");
    }
    std::fs::write(&input, b"\x89PNG\r\n\x1a\nnothing").unwrap();
    let read = probe(&tools(), folder.path(), Format::Png).await;
    assert_eq!(read, Err(Failure::File(failure::UNREADABLE)));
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
async fn only_its_own_limits_can_be_changed() {
    let folder = common::folder();
    let mut other = std::process::Command::new("/bin/sleep")
        .arg("30")
        .spawn()
        .unwrap();
    let limits = format!("/proc/{}/limits", other.id());
    let set = |files: u32| format!("prlimit --pid {} --nofile={files}:{files}", other.id());
    // Allowed without the sandbox, so the refusal below is the sandbox's.
    let plain = std::process::Command::new("/bin/bash")
        .args(["-c", &set(200)])
        .status();
    assert!(plain.unwrap().success());
    let before = std::fs::read_to_string(&limits).unwrap();
    let out = bash(folder.path(), &set(100), BUDGET).await;
    let after = std::fs::read_to_string(&limits).unwrap();
    other.kill().unwrap();
    other.wait().unwrap();
    assert!(matches!(out, Err(RunError::Failed { .. })), "{out:?}");
    assert_eq!(after, before);

    let own = bash(folder.path(), "ulimit -n 64; ulimit -n", BUDGET).await;
    assert_eq!(own.unwrap(), "64\n");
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
async fn what_a_program_started_ends_with_it() {
    let folder = common::folder();
    // Into files of its own: the wall refuses `/dev/null`, and nothing would start.
    let script = "sleep 30 > out 2> err & echo $! > pid; sleep 0.2; [ -d /proc/$! ] && echo runs";
    let out = bash(folder.path(), script, BUDGET).await.unwrap();
    assert_eq!(out, "runs\n");
    tokio::time::sleep(Duration::from_millis(300)).await;
    let pid = std::fs::read_to_string(folder.path().join("pid")).unwrap();
    let state = std::fs::read_to_string(format!("/proc/{}/stat", pid.trim()));
    assert!(
        state.is_err() || state.unwrap().contains(") Z"),
        "still running"
    );
}

#[test]
fn it_says_how_much_of_the_file_wall_is_up() {
    let folder = common::folder();
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_cyex-tv-media-worker"))
        .args(["sandbox", "5", "1073741824", "0"])
        .arg(folder.path())
        .output()
        .unwrap();
    assert!(out.status.success());
    let said = String::from_utf8(out.stdout).unwrap();
    assert!(["Full", "Partial"].contains(&said.trim()), "{said}");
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
