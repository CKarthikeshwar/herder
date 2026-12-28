//! Handing this process over to another program.

use std::process::Command;

/// Runs `command` in place of this process; returns only if that fails.
#[cfg(unix)]
pub fn replace(command: &mut Command) -> std::io::Error {
    std::os::unix::process::CommandExt::exec(command)
}

/// Windows cannot replace a running process: runs `command`, waits for it and exits with its
/// status; returns only if it cannot be run.
#[cfg(windows)]
pub fn replace(command: &mut Command) -> std::io::Error {
    match command.status() {
        Ok(status) => std::process::exit(status.code().unwrap_or(1)),
        Err(err) => err,
    }
}
