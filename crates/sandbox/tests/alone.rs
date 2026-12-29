//! A process that does all its work itself. The wall stays up for good, so this is the only test
//! in its program.
#![cfg(target_os = "linux")]

use std::io::ErrorKind;
use std::process::Command;

use cyex_tv_sandbox::{Limits, confine_alone};

#[test]
fn a_process_that_works_alone_starts_threads_and_no_other_process() {
    // Not there, so nothing runs: only whether a process may be made for it shows.
    let start = || {
        Command::new("/not/there")
            .status()
            .map_err(|err| err.kind())
            .unwrap_err()
    };
    assert_eq!(start(), ErrorKind::NotFound);
    let confined = std::thread::spawn(move || {
        confine_alone(Limits {
            cpu_seconds: 60,
            memory: 8 << 30,
            file_size: 1 << 40,
        })
        .unwrap();
        let thread = std::thread::spawn(|| 7).join().unwrap();
        (thread, start())
    });
    assert_eq!(confined.join().unwrap(), (7, ErrorKind::PermissionDenied));
}
