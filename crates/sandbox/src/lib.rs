//! The wall a process puts up around itself before it reads a file a stranger made (ADR 0093,
//! ADR 0103), so that a bug in a decoder doesn't reach anything worth having:
//!
//! - CPU time, address space and file size are limited, and no core dump is written;
//! - it ends with the process that started it, and is the first the kernel ends when memory runs
//!   out;
//! - a seccomp filter refuses sockets, `io_uring` (which can open them too), tracing or
//!   signalling other processes, changing their limits, leaving its process group, and new
//!   namespaces;
//! - Landlock leaves it the files it names and nothing else. This part needs Linux 6.2 for all
//!   of it; [`confine`] says how much the kernel put up, and the rest holds without it.
//!
//! It can't be taken down again, and what the process starts or becomes is inside it too. Linux
//! only: on another system [`confine`] fails.
//!
//! [`run`] starts such a program and ends it with all it started; [`reader`] is for a service that
//! starts its own binary again to read one file.

use std::path::Path;

use serde::{Deserialize, Serialize};

pub mod reader;
pub mod run;

/// What a confined process may use.
#[derive(Clone, Copy, Debug)]
pub struct Limits {
    pub cpu_seconds: u64,
    /// Address space in bytes, which is more than the memory really used.
    pub memory: u64,
    /// The largest file it may write, in bytes.
    pub file_size: u64,
}

/// The files a confined process may open. What is open already stays open.
#[derive(Clone, Copy, Debug, Default)]
pub struct Files<'a> {
    /// Files and folders to read and to run programs from.
    pub read: &'a [&'a Path],
    /// Folders to read and write ordinary files and folders in (no links, pipes or devices).
    pub write: &'a [&'a Path],
}

/// How much of the wall around files the kernel put up.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum FileWall {
    Full,
    /// An older kernel: some ways to change files stay open.
    Partial,
    /// No Landlock: the process sees every file its user sees.
    Missing,
}

/// Confines this process for good. Call it before any thread is started: threads that run
/// already stay outside. An error means that the wall isn't up; don't read the file then.
#[cfg(target_os = "linux")]
pub fn confine(limits: Limits, files: Files<'_>) -> Result<FileWall, String> {
    linux::confine(limits, files, linux::Others::Allowed)
}

#[cfg(not(target_os = "linux"))]
pub fn confine(_limits: Limits, _files: Files<'_>) -> Result<FileWall, String> {
    Err("the sandbox needs Linux".to_owned())
}

/// [`confine`] for a process that does all its work itself: it opens no files and starts no other
/// process, only threads.
#[cfg(target_os = "linux")]
pub fn confine_alone(limits: Limits) -> Result<FileWall, String> {
    linux::confine(limits, Files::default(), linux::Others::Refused)
}

#[cfg(not(target_os = "linux"))]
pub fn confine_alone(_limits: Limits) -> Result<FileWall, String> {
    Err("the sandbox needs Linux".to_owned())
}

/// Keeps other processes of the same user from reading this one's memory and environment
/// through `/proc`, where the storage and database keys are.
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

    use landlock::{
        ABI, Access, AccessFs, CompatLevel, Compatible, Ruleset, RulesetAttr, RulesetCreatedAttr,
        RulesetStatus, path_beneath_rules,
    };
    use rustix::process::{Resource, Rlimit, Signal, setrlimit};
    use seccompiler::{
        BpfProgram, SeccompAction, SeccompCmpArgLen, SeccompCmpOp, SeccompCondition, SeccompFilter,
        SeccompRule, TargetArch,
    };

    use super::{FileWall, Files, Limits};

    /// Whether a confined process may start others.
    #[derive(Clone, Copy, PartialEq, Eq)]
    pub enum Others {
        Allowed,
        Refused,
    }

    /// System calls refused, as (x86_64, aarch64) numbers: seccompiler has no names of its own.
    const REFUSED: [(i64, i64); 19] = [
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
        (424, 424), // pidfd_send_signal
        (434, 434), // pidfd_open
        (438, 438), // pidfd_getfd
        (272, 97),  // unshare
        (308, 268), // setns
        (321, 280), // bpf
        (109, 154), // setpgid
        (112, 157), // setsid
    ];
    /// x86_64 kernels may take the same calls a second time under this bit (the x32 ABI).
    const X32: i64 = 0x4000_0000;
    /// The refused calls that have a number of their own there: ptrace, rt_sigqueueinfo,
    /// rt_tgsigqueueinfo, process_vm_readv, process_vm_writev.
    const REFUSED_X32: [i64; 5] = [521, 524, 536, 539, 540];
    /// Sends a signal to a thread of any process: allowed for the process's own, for `abort`.
    const TGKILL: (i64, i64) = (234, 131);
    /// Changes any process's limits: allowed for one's own, which is asked for as 0.
    const PRLIMIT: (i64, i64) = (302, 261);
    const CLONE: (i64, i64) = (56, 220);
    /// Its flags are in memory, where a filter can't look.
    const CLONE3: (i64, i64) = (435, 435);
    /// The flags of `clone` that make a namespace: mount, cgroup, uts, ipc, user, pid, net.
    const NAMESPACES: [u64; 7] = [
        0x0002_0000,
        0x0200_0000,
        0x0400_0000,
        0x0800_0000,
        0x1000_0000,
        0x2000_0000,
        0x4000_0000,
    ];
    /// The flag of `clone` that makes a thread and not a process.
    const THREAD: u64 = 0x0001_0000;
    /// fork and vfork, which only x86_64 has besides `clone`.
    const FORK: [i64; 2] = [57, 58];

    const EACCES: u32 = 13;
    const ENOSYS: u32 = 38;

    fn text(err: impl std::fmt::Display) -> String {
        err.to_string()
    }

    pub fn confine(limits: Limits, files: Files<'_>, others: Others) -> Result<FileWall, String> {
        rustix::process::set_parent_process_death_signal(Some(Signal::KILL)).map_err(text)?;
        // Raising one's own score needs no right; without it the container's limit still holds.
        let _ = std::fs::write("/proc/self/oom_score_adj", "1000");
        limit(Resource::Cpu, limits.cpu_seconds, limits.cpu_seconds + 5)?;
        limit(Resource::Fsize, limits.file_size, limits.file_size)?;
        limit(Resource::Core, 0, 0)?;
        limit(Resource::Nofile, 256, 256)?;
        let wall = files_only(files).map_err(text)?;
        // Also sets no_new_privs. Nothing after it needs a refused call.
        for filter in filters(others)? {
            seccompiler::apply_filter(&filter).map_err(text)?;
        }
        // Last: putting up the rest needs memory too.
        limit(Resource::As, limits.memory, limits.memory)?;
        Ok(wall)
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

    /// Landlock, as much of it as the kernel has.
    fn files_only(files: Files<'_>) -> Result<FileWall, landlock::RulesetError> {
        let abi = ABI::V3;
        let special = AccessFs::MakeSym
            | AccessFs::MakeFifo
            | AccessFs::MakeSock
            | AccessFs::MakeChar
            | AccessFs::MakeBlock;
        let status = Ruleset::default()
            .set_compatibility(CompatLevel::BestEffort)
            .handle_access(AccessFs::from_all(abi))?
            .create()?
            .add_rules(path_beneath_rules(files.read, AccessFs::from_read(abi)))?
            .add_rules(path_beneath_rules(
                files.write,
                AccessFs::from_all(abi) & !special,
            ))?
            .restrict_self()?;
        Ok(match status.ruleset {
            RulesetStatus::FullyEnforced => FileWall::Full,
            RulesetStatus::PartiallyEnforced => FileWall::Partial,
            RulesetStatus::NotEnforced => FileWall::Missing,
        })
    }

    /// The numbers one call has on this machine.
    fn numbers((x86_64, aarch64): (i64, i64)) -> Vec<i64> {
        if cfg!(target_arch = "x86_64") {
            vec![x86_64, x86_64 | X32]
        } else {
            vec![aarch64]
        }
    }

    /// Matches a call whose argument `index`, cut to the bits of `mask`, is `value`.
    fn argument(index: u8, how: SeccompCmpOp, value: u64) -> Result<SeccompRule, String> {
        SeccompCondition::new(index, SeccompCmpArgLen::Dword, how, value)
            .and_then(|condition| SeccompRule::new(vec![condition]))
            .map_err(text)
    }

    /// Two, as a filter gives one answer to all it refuses: `clone3` must look as if the kernel
    /// didn't have it, so that the C library starts its threads with `clone` instead.
    fn filters(others: Others) -> Result<[BpfProgram; 2], String> {
        let mut refused: BTreeMap<i64, Vec<SeccompRule>> = REFUSED
            .into_iter()
            .flat_map(numbers)
            .map(|number| (number, vec![]))
            .collect();
        if cfg!(target_arch = "x86_64") {
            refused.extend(REFUSED_X32.map(|number| (number | X32, vec![])));
        }
        let own = u64::from(std::process::id());
        for number in numbers(TGKILL) {
            refused.insert(number, vec![argument(0, SeccompCmpOp::Ne, own)?]);
        }
        for number in numbers(PRLIMIT) {
            refused.insert(number, vec![argument(0, SeccompCmpOp::Ne, 0)?]);
        }
        let mut starts = NAMESPACES
            .iter()
            .map(|&flag| argument(0, SeccompCmpOp::MaskedEq(flag), flag))
            .collect::<Result<Vec<_>, _>>()?;
        if others == Others::Refused {
            starts.push(argument(0, SeccompCmpOp::MaskedEq(THREAD), 0)?);
            if cfg!(target_arch = "x86_64") {
                refused.extend(FORK.map(|number| (number, vec![])));
                refused.extend(FORK.map(|number| (number | X32, vec![])));
            }
        }
        for number in numbers(CLONE) {
            refused.insert(number, starts.clone());
        }
        let absent = numbers(CLONE3).into_iter().map(|n| (n, vec![])).collect();
        Ok([filter(refused, EACCES)?, filter(absent, ENOSYS)?])
    }

    fn filter(rules: BTreeMap<i64, Vec<SeccompRule>>, answer: u32) -> Result<BpfProgram, String> {
        let arch: TargetArch = std::env::consts::ARCH.try_into().map_err(text)?;
        SeccompFilter::new(
            rules,
            SeccompAction::Allow,
            SeccompAction::Errno(answer),
            arch,
        )
        .and_then(BpfProgram::try_from)
        .map_err(text)
    }
}
