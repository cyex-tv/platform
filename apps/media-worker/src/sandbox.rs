//! The wall around ffmpeg (ADR 0093). ffmpeg reads files strangers made, so a bug in one of its
//! decoders must not reach anything worth having.
//!
//! The worker never starts ffmpeg itself. It starts its own binary as
//! `cyex-tv-media-worker sandbox <cpu s> <memory> <file size> <folder> <program> <args..>`, which
//! limits itself and then becomes the program (`exec`), so killing it kills ffmpeg:
//!
//! - CPU time, address space and file size are limited, and no core dump is written;
//! - it dies with the worker, and is the first the kernel ends when memory runs out;
//! - a seccomp filter refuses sockets, `io_uring` (which can open them too), tracing other
//!   processes, signalling them, and new namespaces;
//! - Landlock leaves it the job's folder, for ordinary files and folders only (no links or
//!   pipes the worker could trip over), and the system's programs and libraries to read. This
//!   part needs Linux 5.13; without it the worker says so at start and the rest still holds.
//!
//! The environment is already empty and there is no stdin ([`crate::run`]). Linux only: on
//! another system the worker runs ffmpeg directly, for development.

/// The hidden subcommand.
pub const COMMAND: &str = "sandbox";
/// The exit code when the wall couldn't be put up: ffmpeg was never started.
pub const EXIT_FAILED: u8 = 97;

/// What one program may use.
#[derive(Clone, Copy, Debug)]
pub struct Limits {
    pub cpu_seconds: u64,
    /// Address space in bytes, which is more than the memory really used.
    pub memory: u64,
    /// The largest file it may write, in bytes.
    pub file_size: u64,
}

/// Runs the subcommand with the arguments after its name. Returns only when it failed.
#[cfg(target_os = "linux")]
pub fn enter(args: Vec<std::ffi::OsString>) -> String {
    match linux::enter(args) {
        Ok(never) => match never {},
        Err(err) => err,
    }
}

#[cfg(not(target_os = "linux"))]
pub fn enter(_args: Vec<std::ffi::OsString>) -> String {
    "the sandbox needs Linux".to_owned()
}

/// Keeps other processes of the same user (ffmpeg) from reading this one's memory and
/// environment through `/proc`, where the storage and database keys are.
pub fn protect_this_process() {
    #[cfg(target_os = "linux")]
    if let Err(err) =
        rustix::process::set_dumpable_behavior(rustix::process::DumpableBehavior::NotDumpable)
    {
        tracing::warn!(error = %err, "this process's memory stays readable to its user");
    }
}

#[cfg(target_os = "linux")]
mod linux {
    use std::collections::BTreeMap;
    use std::convert::Infallible;
    use std::ffi::OsString;
    use std::os::unix::process::CommandExt;
    use std::path::Path;

    use landlock::{
        ABI, Access, AccessFs, CompatLevel, Compatible, Ruleset, RulesetAttr, RulesetCreatedAttr,
        path_beneath_rules,
    };
    use rustix::process::{Resource, Rlimit, Signal, setrlimit};
    use seccompiler::{BpfProgram, SeccompAction, SeccompFilter, TargetArch};

    /// Where programs and libraries are.
    const SYSTEM: [&str; 5] = ["/usr", "/lib", "/lib64", "/bin", "/etc/ld.so.cache"];

    /// System calls refused, as (x86_64, aarch64) numbers: seccompiler has no names of its own.
    const REFUSED: [(i64, i64); 16] = [
        (41, 198),  // socket
        (53, 199),  // socketpair
        (42, 203),  // connect
        (101, 117), // ptrace
        (310, 270), // process_vm_readv
        (311, 271), // process_vm_writev
        (425, 425), // io_uring_setup
        (62, 129),  // kill
        (200, 130), // tkill (`abort` uses tgkill)
        (129, 138), // rt_sigqueueinfo
        (297, 240), // rt_tgsigqueueinfo
        (434, 434), // pidfd_open
        (438, 438), // pidfd_getfd
        (272, 97),  // unshare
        (308, 268), // setns
        (321, 280), // bpf
    ];
    /// x86_64 kernels may take the same calls a second time under this bit (the x32 ABI).
    const X32: i64 = 0x4000_0000;

    fn text(err: impl std::fmt::Display) -> String {
        err.to_string()
    }

    pub fn enter(args: Vec<OsString>) -> Result<Infallible, String> {
        let mut args = args.into_iter();
        let mut number = || -> Result<u64, String> {
            args.next()
                .and_then(|v| v.to_str().and_then(|v| v.parse().ok()))
                .ok_or_else(|| "sandbox: three numbers first".to_owned())
        };
        let (cpu, memory, file_size) = (number()?, number()?, number()?);
        let folder = args.next().ok_or("sandbox: no folder")?;
        let program = args.next().ok_or("sandbox: no program")?;

        rustix::process::set_parent_process_death_signal(Some(Signal::KILL)).map_err(text)?;
        // Raising one's own score needs no right; without it the container's limit still holds.
        let _ = std::fs::write("/proc/self/oom_score_adj", "1000");
        limit(Resource::Cpu, cpu, cpu + 5)?;
        limit(Resource::As, memory, memory)?;
        limit(Resource::Fsize, file_size, file_size)?;
        limit(Resource::Core, 0, 0)?;
        limit(Resource::Nofile, 256, 256)?;
        files_only(Path::new(&folder), Path::new(&program)).map_err(text)?;
        // Also sets no_new_privs. Last, as nothing after it needs a refused call.
        seccompiler::apply_filter(&filter()?).map_err(text)?;
        Err(text(std::process::Command::new(program).args(args).exec()))
    }

    fn limit(what: Resource, soft: u64, hard: u64) -> Result<(), String> {
        setrlimit(
            what,
            Rlimit {
                current: Some(soft),
                maximum: Some(hard),
            },
        )
        .map_err(|err| format!("limiting {what:?}: {err}"))
    }

    /// Landlock: read the system's programs and `program`, read and write `folder`, nothing else. Best effort,
    /// so an older kernel still runs (see the module's docs).
    fn files_only(folder: &Path, program: &Path) -> Result<(), landlock::RulesetError> {
        let abi = ABI::V3;
        let special = AccessFs::MakeSym
            | AccessFs::MakeFifo
            | AccessFs::MakeSock
            | AccessFs::MakeChar
            | AccessFs::MakeBlock;
        Ruleset::default()
            .set_compatibility(CompatLevel::BestEffort)
            .handle_access(AccessFs::from_all(abi))?
            .create()?
            .add_rules(path_beneath_rules(SYSTEM, AccessFs::from_read(abi)))?
            .add_rules(path_beneath_rules([program], AccessFs::from_read(abi)))?
            .add_rules(path_beneath_rules(
                [folder],
                AccessFs::from_all(abi) & !special,
            ))?
            .restrict_self()?;
        Ok(())
    }

    fn filter() -> Result<BpfProgram, String> {
        let arch: TargetArch = std::env::consts::ARCH.try_into().map_err(text)?;
        let mut rules = BTreeMap::new();
        for (x86_64, aarch64) in REFUSED {
            if cfg!(target_arch = "x86_64") {
                rules.insert(x86_64, vec![]);
                rules.insert(x86_64 | X32, vec![]);
            } else {
                rules.insert(aarch64, vec![]);
            }
        }
        SeccompFilter::new(
            rules,
            SeccompAction::Allow,
            // EACCES
            SeccompAction::Errno(13),
            arch,
        )
        .and_then(BpfProgram::try_from)
        .map_err(text)
    }
}
