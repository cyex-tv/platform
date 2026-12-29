//! The media worker (ADR 0093): converts uploaded offline screens (`offline_screen.convert`) and
//! deletes their files (`offline_screen.delete`), one job at a time.
//!
//! `cyex-tv-media-worker sandbox ..` is this service starting ffmpeg, or itself as `picture-size`
//! to read a picture's header; see `cyex_tv_media_worker::sandbox`. `cyex-tv-media-worker convert
//! <folder>` converts the file `input` in a folder the way a job does, with no database and no
//! storage: for trying the image or looking into a file.

use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Duration;

use cyex_tv_media_worker::jobs::{Media, handlers};
use cyex_tv_media_worker::run::Tools;
use cyex_tv_media_worker::{INPUT, clean, convert, probe, sandbox};
use cyex_tv_shared::config::{Config, ConfigError, LogFormat};
use cyex_tv_shared::{logging, shutdown};
use cyex_tv_storage::{S3Config, Store};
use cyex_tv_worker::purge::Purge;
use cyex_tv_worker::{Ctx, Limits, run_one};

type Error = Box<dyn std::error::Error>;

/// One try may take 10 minutes; another worker may take the job over after 15.
const LIMITS: Limits = Limits {
    lease: Duration::from_secs(15 * 60),
    timeout: Duration::from_secs(10 * 60),
    poll: Duration::from_secs(2),
};
const CLEAN_EVERY: Duration = Duration::from_secs(10 * 60);

fn main() -> ExitCode {
    let mut args = std::env::args_os().skip(1);
    let done = match args.next() {
        Some(command) if command == sandbox::COMMAND => {
            // Before any thread or runtime exists: it turns this process into ffmpeg.
            return match sandbox::enter(args.collect()) {
                Ok(wall) => {
                    println!("{wall:?}");
                    ExitCode::SUCCESS
                }
                Err(err) => {
                    eprintln!("{err}");
                    ExitCode::from(sandbox::EXIT_FAILED)
                }
            };
        }
        Some(command) if command == probe::SIZE_COMMAND => {
            // Started inside the sandbox, in the job's folder.
            return match probe::size_from_header(Path::new(INPUT)) {
                Some((width, height)) => {
                    println!("{width} {height}");
                    ExitCode::SUCCESS
                }
                None => ExitCode::FAILURE,
            };
        }
        Some(command) if command == "convert" => match args.next() {
            Some(folder) => convert_folder(folder.into()),
            None => Err("convert: which folder?".into()),
        },
        Some(_) => Err("unknown command".into()),
        None => serve(),
    };
    match done {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("Error: {err}");
            ExitCode::FAILURE
        }
    }
}

fn env(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|v| !v.trim().is_empty())
}

/// A program's path. Absolute, so nothing found by searching is ever run.
fn program(name: &'static str, default: &str) -> Result<PathBuf, ConfigError> {
    let path = PathBuf::from(env(name).unwrap_or_else(|| default.to_owned()));
    let invalid = |reason: &str| ConfigError::Invalid {
        name,
        reason: format!("{}: {reason}", path.display()),
    };
    if !path.is_absolute() {
        return Err(invalid("use an absolute path"));
    }
    if !path.is_file() {
        return Err(invalid("no such file"));
    }
    Ok(path)
}

fn tools() -> Result<Tools, Error> {
    Ok(Tools {
        ffmpeg: program("CYEX_TV_FFMPEG", "/usr/local/bin/ffmpeg")?,
        ffprobe: program("CYEX_TV_FFPROBE", "/usr/local/bin/ffprobe")?,
        sandbox: if cfg!(target_os = "linux") {
            Some(std::env::current_exe()?)
        } else {
            tracing::warn!("no sandbox around ffmpeg on this system; for development only");
            None
        },
    })
}

#[tokio::main]
async fn convert_folder(folder: PathBuf) -> Result<(), Error> {
    logging::init("info", LogFormat::Pretty);
    let (stage, _seen) = tokio::sync::watch::channel(convert::Stage::Checking);
    let screen = convert::convert(&tools()?, &folder.canonicalize()?, &stage).await?;
    println!("{screen:#?}");
    Ok(())
}

#[tokio::main]
async fn serve() -> Result<(), Error> {
    // The worker serves no HTTP; the bind address is unused.
    let cfg = Config::from_env(SocketAddr::from(([127, 0, 0, 1], 0)))?;
    logging::init(&cfg.log_filter, cfg.log_format);
    let store = S3Config::from_media_source(env)?.ok_or(
        "offline screens are off: set CYEX_TV_MEDIA_S3_ENDPOINT, _BUCKET, _ACCESS_KEY_ID and \
         _SECRET_ACCESS_KEY, or don't start this service",
    )?;
    let public_url = env("CYEX_TV_MEDIA_URL").ok_or(ConfigError::Missing("CYEX_TV_MEDIA_URL"))?;
    let tools = tools()?;
    sandbox::protect_this_process();
    let temp = env("CYEX_TV_MEDIA_TEMP").map_or_else(std::env::temp_dir, PathBuf::from);
    if let Err(err) = clean::leftovers(&temp) {
        tracing::warn!(error = %err, "removing old job folders failed");
    }

    let db = cyex_tv_db::connect(&cfg).await?;
    // The same Cloudflare token as the main worker's, with this bucket's address.
    let purge = Purge::from_env(env)?.map(|purge| Purge {
        cdn_url: public_url.trim().trim_end_matches('/').to_owned(),
        ..purge
    });
    if purge.is_none() {
        tracing::warn!("CYEX_TV_CLOUDFLARE_PURGE_TOKEN not set; removed screens stay cached");
    }
    let registry = cyex_tv_shared::metrics::Registry::new();
    if let Some(addr) = cyex_tv_shared::metrics::bind_from(env)? {
        tokio::spawn(cyex_tv_shared::metrics::serve(
            addr,
            registry.clone(),
            None,
            shutdown::signal(),
        ));
    }
    let (stop, stopping) = tokio::sync::watch::channel(false);
    tokio::spawn(async move {
        shutdown::signal().await;
        let _ = stop.send(true);
    });
    let media = Media {
        store: Store::s3(store)?,
        tools,
        temp,
        purge,
        stop: stopping.clone(),
    };
    check_ffmpeg(&media).await?;
    let handlers = handlers(&media).with_metrics(registry);
    tracing::info!(kinds = ?handlers.kinds(), "media worker started");
    let ctx = Ctx {
        db,
        store: None,
        purge: None,
        polar: None,
        stripe: None,
    };

    let mut stopping = stopping;
    let mut cleaner = tokio::time::interval(CLEAN_EVERY);
    cleaner.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    while !*stopping.borrow() {
        match run_one(&ctx, &handlers, LIMITS).await {
            Ok(Some(_)) => continue,
            Ok(None) => {}
            Err(err) => tracing::error!(error = %err, "job loop error"),
        }
        tokio::select! {
            _ = stopping.changed() => {}
            _ = cleaner.tick() => match clean::round(&ctx.db, &media.store).await {
                Ok(0) => {}
                Ok(n) => tracing::info!(handled = n, "abandoned uploads cleaned up"),
                Err(err) => tracing::error!(error = %err, "clean-up failed"),
            },
            () = tokio::time::sleep(LIMITS.poll) => {}
        }
    }
    Ok(())
}

/// Starts ffmpeg once, as the jobs do: a missing library or a refused sandbox shows here and not
/// as failed uploads.
async fn check_ffmpeg(media: &Media) -> Result<(), Error> {
    use cyex_tv_media_worker::run::{Budget, run};
    let budget = Budget {
        wall: Duration::from_secs(30),
        limits: sandbox::Limits {
            cpu_seconds: 30,
            memory: 1 << 30,
            file_size: 1 << 20,
        },
    };
    if let Some(own) = &media.tools.sandbox {
        let out = tokio::process::Command::new(own)
            .args([sandbox::COMMAND, "5", "1073741824", "0"])
            .arg(&media.temp)
            .env_clear()
            .output()
            .await?;
        match String::from_utf8_lossy(&out.stdout).trim() {
            "Full" => tracing::info!("ffmpeg gets its job's folder and no other file"),
            wall => tracing::warn!(
                wall,
                "this kernel's Landlock can't keep ffmpeg from all other files"
            ),
        }
    }
    for program in [&media.tools.ffmpeg, &media.tools.ffprobe] {
        let args = ["-hide_banner".to_owned(), "-version".to_owned()];
        let out = run(&media.tools, program, &media.temp, &args, budget, None)
            .await
            .map_err(|err| format!("{}: {err}", program.display()))?;
        let version = String::from_utf8_lossy(&out);
        tracing::info!(
            version = version.lines().next().unwrap_or_default(),
            "found"
        );
    }
    Ok(())
}
