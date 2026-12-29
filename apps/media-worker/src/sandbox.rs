//! Starting ffmpeg inside the wall of [`cyex_tv_sandbox`] (ADR 0093). ffmpeg reads files strangers
//! made, so a bug in one of its decoders must not reach anything worth having.
//!
//! The worker never starts ffmpeg itself. It starts its own binary as
//! `cyex-tv-media-worker sandbox <cpu s> <memory> <file size> <folder> <program> <args..>`, which
//! confines itself and then becomes the program (`exec`), so killing it kills ffmpeg. Of files it
//! has the job's folder, and the system's programs and libraries to read. Without a program it
//! only says how much of the wall around files the kernel put up, which the worker logs at start.
//!
//! The environment is already empty and there is no stdin ([`crate::run`]). Linux only: on
//! another system the worker runs ffmpeg directly, for development.

pub use cyex_tv_sandbox::{FileWall, Limits, protect_this_process};

/// The hidden subcommand.
pub const COMMAND: &str = "sandbox";
/// The exit code when the wall couldn't be put up: ffmpeg was never started.
pub const EXIT_FAILED: u8 = cyex_tv_sandbox::run::EXIT_NOT_CONFINED;

/// Runs the subcommand with the arguments after its name. With a program to become it returns
/// only when that failed.
#[cfg(target_os = "linux")]
pub fn enter(args: Vec<std::ffi::OsString>) -> Result<FileWall, String> {
    linux::enter(args)
}

#[cfg(not(target_os = "linux"))]
pub fn enter(_args: Vec<std::ffi::OsString>) -> Result<FileWall, String> {
    Err("the sandbox needs Linux".to_owned())
}

#[cfg(target_os = "linux")]
mod linux {
    use std::ffi::OsString;
    use std::os::unix::process::CommandExt;
    use std::path::Path;

    use cyex_tv_sandbox::{FileWall, Files, Limits, confine};

    /// Where programs and libraries are.
    const SYSTEM: [&str; 6] = [
        "/usr",
        "/lib",
        "/lib64",
        "/bin",
        "/etc/ld.so.cache",
        "/nix/store",
    ];

    pub fn enter(args: Vec<OsString>) -> Result<FileWall, String> {
        let mut args = args.into_iter();
        let mut number = || -> Result<u64, String> {
            args.next()
                .and_then(|v| v.to_str().and_then(|v| v.parse().ok()))
                .ok_or_else(|| "sandbox: three numbers first".to_owned())
        };
        let limits = Limits {
            cpu_seconds: number()?,
            memory: number()?,
            file_size: number()?,
        };
        let folder = args.next().ok_or("sandbox: no folder")?;
        let program = args.next();
        let read: Vec<&Path> = SYSTEM
            .iter()
            .map(Path::new)
            .chain(program.as_deref().map(Path::new))
            .collect();
        let wall = confine(
            limits,
            Files {
                read: &read,
                write: &[Path::new(&folder)],
            },
        )?;
        match program {
            Some(program) => Err(std::process::Command::new(program)
                .args(args)
                .exec()
                .to_string()),
            None => Ok(wall),
        }
    }
}
