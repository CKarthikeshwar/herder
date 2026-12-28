//! The Unix side of [`super`].

use std::fs::{File, Metadata, Permissions};
use std::io;
use std::net::IpAddr;
use std::path::Path;

pub mod fs {
    use super::*;
    use std::os::unix::fs::PermissionsExt;
    pub use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, symlink};

    /// Syncs the directory `dir`, so a rename in it survives a crash.
    pub fn sync_dir(dir: &Path) -> io::Result<()> {
        File::open(dir)?.sync_all()
    }

    /// Renames `from` to `to`; Unix renames over open files.
    pub fn rename(from: &Path, to: &Path) -> io::Result<()> {
        std::fs::rename(from, to)
    }

    /// A path as a client gave it; clients write Unix paths, which are this machine's own.
    pub fn from_client_path(path: &Path) -> std::path::PathBuf {
        path.to_owned()
    }

    /// A path as clients show it.
    pub fn to_client_path(path: &Path) -> String {
        path.display().to_string()
    }

    /// The folder clients see as `/`.
    pub fn client_root() -> Option<Vec<String>> {
        None
    }

    pub fn mode(meta: &Metadata) -> u32 {
        meta.permissions().mode()
    }

    pub fn set_mode(path: &Path, mode: u32) -> io::Result<()> {
        std::fs::set_permissions(path, Permissions::from_mode(mode))
    }

    pub fn set_file_mode(file: &File, mode: u32) -> io::Result<()> {
        file.set_permissions(Permissions::from_mode(mode))
    }

    pub fn is_executable(meta: &Metadata) -> bool {
        mode(meta) & 0o111 != 0
    }

    /// Removes a file or a symlink.
    pub fn remove_file_or_link(path: &Path) -> io::Result<()> {
        std::fs::remove_file(path)
    }
}

pub mod ipc {
    //! Local sockets: Unix domain sockets at the path given.
    pub use std::os::unix::net::UnixStream as BlockingStream;
    pub use tokio::net::unix::{OwnedReadHalf, OwnedWriteHalf};
    pub use tokio::net::{UnixListener as Listener, UnixStream as Stream};
}

pub mod process {
    use nix::sys::signal::{Signal, kill, killpg};
    use nix::unistd::Pid;
    use tokio::process::Command;

    /// Starts `command` in its own group, so [`kill_tree`] ends whatever it started too.
    pub fn own_group(command: &mut Command) -> &mut Command {
        command.process_group(0)
    }

    /// Asks `pid` to exit, or with `force` kills it. It may have exited already.
    pub fn stop(pid: u32, force: bool) {
        if let Ok(pid) = i32::try_from(pid) {
            let signal = if force {
                Signal::SIGKILL
            } else {
                Signal::SIGTERM
            };
            let _ = kill(Pid::from_raw(pid), signal);
        }
    }

    pub fn uid() -> u32 {
        nix::unistd::getuid().as_raw()
    }

    /// Runs `command` in place of this process; returns only if that fails.
    pub fn replace(command: &mut std::process::Command) -> std::io::Error {
        std::os::unix::process::CommandExt::exec(command)
    }

    pub fn kill_tree(pid: u32) {
        if let Ok(pid) = i32::try_from(pid) {
            // The group is gone already when its last process exited meanwhile.
            let _ = killpg(Pid::from_raw(pid), Signal::SIGKILL);
        }
    }
}

/// A network interface's address.
pub struct Interface {
    pub name: String,
    pub up: bool,
    pub loopback: bool,
    pub ip: IpAddr,
}

pub fn interfaces() -> Vec<Interface> {
    use nix::net::if_::InterfaceFlags;
    nix::ifaddrs::getifaddrs()
        .into_iter()
        .flatten()
        .filter_map(|interface| {
            let address = interface.address?;
            let ip = if let Some(v4) = address.as_sockaddr_in() {
                IpAddr::V4(v4.ip())
            } else {
                IpAddr::V6(address.as_sockaddr_in6()?.ip())
            };
            Some(Interface {
                up: interface.flags.contains(InterfaceFlags::IFF_UP),
                loopback: interface.flags.contains(InterfaceFlags::IFF_LOOPBACK),
                name: interface.interface_name,
                ip,
            })
        })
        .collect()
}

pub fn host_name() -> Option<String> {
    nix::unistd::gethostname().ok()?.into_string().ok()
}

/// The total and free bytes of the volume `dir` is on.
pub fn disk_space(dir: &Path) -> io::Result<(u64, u64)> {
    let stat = nix::sys::statvfs::statvfs(dir)?;
    // Each is a `u64` on Linux under a libc alias, so the casts widen nothing.
    let block = stat.fragment_size() as u64;
    Ok((
        (stat.blocks() as u64).saturating_mul(block),
        (stat.blocks_free() as u64).saturating_mul(block),
    ))
}

/// The shell and its flag that run a command line.
pub fn shell() -> (std::ffi::OsString, &'static str) {
    ("sh".into(), "-c")
}

/// The read end of `pipe`, to read without blocking the runtime.
pub fn async_pipe(pipe: std::io::PipeReader) -> io::Result<tokio::net::unix::pipe::Receiver> {
    tokio::net::unix::pipe::Receiver::from_owned_fd(pipe.into())
}

/// Resolves when the system asks the daemon to stop (`SIGTERM`).
pub fn terminate_signal() -> io::Result<impl Future<Output = ()>> {
    use tokio::signal::unix::{SignalKind, signal};
    let mut sigterm = signal(SignalKind::terminate())?;
    Ok(async move {
        sigterm.recv().await;
    })
}
