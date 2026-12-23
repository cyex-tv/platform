//! Clips made with ffmpeg's own test sources, and the real programs to convert them with. The
//! tests skip where ffmpeg isn't installed, except in CI, which installs it.
#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::process::Command;

use cyex_tv_media_worker::INPUT;
use cyex_tv_media_worker::convert::{self, Screen, Stage};
use cyex_tv_media_worker::run::Tools;
use tempfile::TempDir;

/// The programs on `PATH`, by absolute path, inside the real sandbox on Linux.
pub fn tools() -> Option<Tools> {
    let find = |name: &str| -> Option<PathBuf> {
        let file = format!("{name}{}", std::env::consts::EXE_SUFFIX);
        std::env::split_paths(&std::env::var_os("PATH")?)
            .map(|dir| dir.join(&file))
            .find(|path| path.is_file())
    };
    let (Some(ffmpeg), Some(ffprobe)) = (find("ffmpeg"), find("ffprobe")) else {
        assert!(std::env::var_os("CI").is_none(), "CI has no ffmpeg");
        eprintln!("ffmpeg isn't installed; skipping");
        return None;
    };
    Some(Tools {
        ffmpeg,
        ffprobe,
        sandbox: cfg!(target_os = "linux")
            .then(|| PathBuf::from(env!("CARGO_BIN_EXE_cyex-tv-media-worker"))),
    })
}

/// A job's folder.
pub fn folder() -> TempDir {
    tempfile::tempdir().unwrap()
}

/// Runs ffmpeg in `folder` to make a test file, outside the sandbox.
pub fn make(tools: &Tools, folder: &Path, args: &str) {
    let out = Command::new(&tools.ffmpeg)
        .current_dir(folder)
        .args(["-hide_banner", "-v", "error", "-nostdin", "-y"])
        .args(args.split_whitespace())
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{args}\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

/// Whether this ffmpeg has the reader `name`.
pub fn has_demuxer(tools: &Tools, name: &str) -> bool {
    let out = Command::new(&tools.ffmpeg)
        .args(["-hide_banner", "-demuxers"])
        .output()
        .unwrap();
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .any(|line| line.split_whitespace().nth(1) == Some(name))
}

/// Converts the folder's upload; the error is its `error_code`.
pub async fn convert(tools: &Tools, folder: &Path) -> Result<Screen, String> {
    let (stage, _seen) = tokio::sync::watch::channel(Stage::Checking);
    convert::convert(tools, folder, &stage)
        .await
        .map_err(|err| err.to_string())
}

/// Makes a file with `args` (ending in its name) and converts it.
pub async fn upload(tools: &Tools, args: &str) -> (TempDir, Result<Screen, String>) {
    let folder = folder();
    make(tools, folder.path(), args);
    let name = args.split_whitespace().last().unwrap();
    std::fs::rename(folder.path().join(name), folder.path().join(INPUT)).unwrap();
    let started = std::time::Instant::now();
    let screen = convert(tools, folder.path()).await;
    eprintln!("{args}\n  {:?} in {:?}", screen, started.elapsed());
    (folder, screen)
}

/// ffprobe's answer about a file, as `key=value` lines.
pub fn ask(tools: &Tools, file: &Path, entries: &str) -> String {
    let out = Command::new(&tools.ffprobe)
        .args([
            "-v",
            "error",
            "-show_entries",
            entries,
            "-of",
            "default=nw=1",
        ])
        .arg(file)
        .output()
        .unwrap();
    String::from_utf8_lossy(&out.stdout).replace('\r', "")
}

/// The colours of one frame, 8-bit RGB, scaled to `width` x `height`.
pub fn frame(tools: &Tools, file: &Path, at: f64, width: u32, height: u32) -> Vec<[u8; 3]> {
    // Older ffmpegs don't go by the file's own tag, so say what our videos are.
    let colours = if file.extension().is_some_and(|e| e == "mp4") {
        "scale=in_color_matrix=bt709:in_range=tv,"
    } else {
        ""
    };
    let out = Command::new(&tools.ffmpeg)
        .args(["-v", "error", "-nostdin", "-i"])
        .arg(file)
        .args(["-ss", &at.to_string(), "-frames:v", "1", "-vf"])
        .arg(format!(
            "{colours}format=rgb24,scale={width}:{height}:flags=area,format=rgb24"
        ))
        .args(["-f", "rawvideo", "-"])
        .output()
        .unwrap();
    assert!(
        out.stdout.len() == (width * height * 3) as usize,
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    out.stdout.chunks(3).map(|c| [c[0], c[1], c[2]]).collect()
}

pub fn close(a: [u8; 3], b: [u8; 3], by: u8) -> bool {
    a.iter().zip(b).all(|(a, b)| a.abs_diff(b) <= by)
}
