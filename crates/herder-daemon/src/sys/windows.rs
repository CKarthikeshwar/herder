//! The Windows side of [`super`].

use std::fs::{File, Metadata};
use std::io;
use std::net::IpAddr;
use std::path::Path;

pub mod fs {
    //! Windows has no permission bits. What is created under the user's profile inherits its
    //! ACL, which is private to them, so setting a mode does nothing.
    use super::*;

    pub trait DirBuilderExt {
        fn mode(&mut self, mode: u32) -> &mut Self;
    }

    impl DirBuilderExt for std::fs::DirBuilder {
        fn mode(&mut self, _: u32) -> &mut Self {
            self
        }
    }

    impl DirBuilderExt for tokio::fs::DirBuilder {
        fn mode(&mut self, _: u32) -> &mut Self {
            self
        }
    }

    pub trait OpenOptionsExt {
        fn mode(&mut self, mode: u32) -> &mut Self;
    }

    impl OpenOptionsExt for std::fs::OpenOptions {
        fn mode(&mut self, _: u32) -> &mut Self {
            self
        }
    }

    /// Windows cannot open a directory to sync it; NTFS journals its renames itself.
    pub fn sync_dir(_: &Path) -> io::Result<()> {
        Ok(())
    }

    /// Renames `from` to `to`. Windows refuses while another process has either open, for
    /// one as short-lived as a virus scanner's look or a hook git is running, so this tries
    /// again for up to a second before giving up.
    pub fn rename(from: &Path, to: &Path) -> io::Result<()> {
        const ATTEMPTS: u32 = 20;
        let mut attempt = 1;
        loop {
            match std::fs::rename(from, to) {
                Err(err) if attempt < ATTEMPTS && in_use(&err) => {
                    std::thread::sleep(std::time::Duration::from_millis(50));
                    attempt += 1;
                }
                result => return result,
            }
        }
    }

    /// Whether `err` is Windows refusing because a file is open: access denied (5) or a
    /// sharing violation (32).
    fn in_use(err: &io::Error) -> bool {
        matches!(err.raw_os_error(), Some(5 | 32))
    }

    /// A path as a client gave it. Clients, such as the web app, take a path to start with
    /// `/`, so a drive is written as Git Bash writes it: `/d/Work` is `D:\Work`. Any other
    /// path is as it is.
    pub fn from_client_path(path: &Path) -> std::path::PathBuf {
        let text = path.to_string_lossy().replace('\\', "/");
        let Some(rest) = text.strip_prefix('/') else {
            return path.to_owned();
        };
        let (drive, rest) = rest.split_once('/').unwrap_or((rest, ""));
        let mut letters = drive.chars();
        match (letters.next(), letters.next()) {
            (Some(letter), None) if letter.is_ascii_alphabetic() => {
                std::path::PathBuf::from(format!(
                    "{}:\\{}",
                    letter.to_ascii_uppercase(),
                    rest.replace('/', "\\")
                ))
            }
            _ => path.to_owned(),
        }
    }

    /// A path as clients show it: `D:\Work` as `/d/Work`, which they can walk up and join to.
    pub fn to_client_path(path: &Path) -> String {
        let text = path.display().to_string();
        let mut letters = text.chars();
        match (letters.next(), letters.next()) {
            (Some(letter), Some(':')) if letter.is_ascii_alphabetic() => {
                let rest = text[2..].replace('\\', "/");
                let rest = rest.trim_end_matches('/');
                format!("/{}{rest}", letter.to_ascii_lowercase())
            }
            _ => text,
        }
    }

    /// The drives, which clients see as the folders of `/`.
    pub fn client_root() -> Option<Vec<String>> {
        Some(
            ('a'..='z')
                .filter(|letter| Path::new(&format!("{letter}:\\")).is_dir())
                .map(String::from)
                .collect(),
        )
    }

    pub fn mode(_: &Metadata) -> u32 {
        0o600
    }

    pub fn set_mode(_: &Path, _: u32) -> io::Result<()> {
        Ok(())
    }

    pub fn set_file_mode(_: &File, _: u32) -> io::Result<()> {
        Ok(())
    }

    /// No file mode says so on Windows; what runs is told apart by its extension.
    pub fn is_executable(_: &Metadata) -> bool {
        false
    }

    /// Links the directory `link` to `target`. A junction, unlike a symlink, needs no
    /// privilege.
    pub fn symlink(target: impl AsRef<Path>, link: impl AsRef<Path>) -> io::Result<()> {
        junction::create(target, link)
    }

    /// Removes a file or a link, including a junction, which Windows removes as a directory.
    pub fn remove_file_or_link(path: &Path) -> io::Result<()> {
        std::fs::remove_file(path).or_else(|err| std::fs::remove_dir(path).map_err(|_| err))
    }
}

pub mod ipc {
    //! Local sockets: named pipes, named after the socket path they stand in for. Remote
    //! clients are refused, and the default ACL lets only this user and administrators write.

    use std::io::{self, Read, Write};
    use std::path::Path;
    use std::pin::Pin;
    use std::sync::mpsc;
    use std::task::{Context, Poll};
    use std::time::{Duration, Instant};

    use sha2::{Digest, Sha256};
    use tokio::io::{AsyncRead, AsyncWrite, ReadBuf, ReadHalf, WriteHalf};
    use tokio::net::windows::named_pipe::{
        ClientOptions, NamedPipeClient, NamedPipeServer, ServerOptions,
    };
    use tokio::sync::Mutex;

    pub type OwnedReadHalf = ReadHalf<Stream>;
    pub type OwnedWriteHalf = WriteHalf<Stream>;

    /// `ERROR_PIPE_BUSY`: every instance is taken until the server makes the next.
    const PIPE_BUSY: i32 = 231;
    const BUSY_WAIT: Duration = Duration::from_millis(20);
    const BUSY_LIMIT: Duration = Duration::from_secs(5);

    /// The pipe that stands in for the socket at `path`.
    fn pipe_name(path: &Path) -> String {
        let digest = Sha256::digest(path.as_os_str().as_encoded_bytes());
        let id: String = digest.iter().take(16).map(|b| format!("{b:02x}")).collect();
        let file = path.file_name().unwrap_or_default().to_string_lossy();
        format!(r"\\.\pipe\herder-{id}-{file}")
    }

    #[derive(Debug)]
    pub struct Listener {
        name: String,
        next: Mutex<NamedPipeServer>,
    }

    impl Listener {
        /// Fails when a pipe of this name exists, so no one else's is joined.
        pub fn bind(path: impl AsRef<Path>) -> io::Result<Self> {
            let name = pipe_name(path.as_ref());
            let first = ServerOptions::new()
                .first_pipe_instance(true)
                .reject_remote_clients(true)
                .create(&name)?;
            // An empty file where the socket would be, for whatever waits for it to appear.
            std::fs::write(path.as_ref(), b"")?;
            Ok(Self {
                name,
                next: Mutex::new(first),
            })
        }

        pub async fn accept(&self) -> io::Result<(Stream, ())> {
            let mut next = self.next.lock().await;
            next.connect().await?;
            let fresh = ServerOptions::new()
                .reject_remote_clients(true)
                .create(&self.name)?;
            let connected = std::mem::replace(&mut *next, fresh);
            Ok((Stream::Server(connected), ()))
        }
    }

    #[derive(Debug)]
    pub enum Stream {
        Server(NamedPipeServer),
        Client(NamedPipeClient),
    }

    impl Stream {
        pub async fn connect(path: impl AsRef<Path>) -> io::Result<Self> {
            let name = pipe_name(path.as_ref());
            let start = Instant::now();
            loop {
                match ClientOptions::new().open(&name) {
                    Ok(client) => return Ok(Self::Client(client)),
                    Err(err)
                        if err.raw_os_error() == Some(PIPE_BUSY)
                            && start.elapsed() < BUSY_LIMIT =>
                    {
                        tokio::time::sleep(BUSY_WAIT).await;
                    }
                    Err(err) => return Err(err),
                }
            }
        }

        pub fn into_split(self) -> (OwnedReadHalf, OwnedWriteHalf) {
            tokio::io::split(self)
        }
    }

    impl AsyncRead for Stream {
        fn poll_read(
            self: Pin<&mut Self>,
            cx: &mut Context<'_>,
            buf: &mut ReadBuf<'_>,
        ) -> Poll<io::Result<()>> {
            match self.get_mut() {
                Self::Server(pipe) => Pin::new(pipe).poll_read(cx, buf),
                Self::Client(pipe) => Pin::new(pipe).poll_read(cx, buf),
            }
        }
    }

    impl AsyncWrite for Stream {
        fn poll_write(
            self: Pin<&mut Self>,
            cx: &mut Context<'_>,
            buf: &[u8],
        ) -> Poll<io::Result<usize>> {
            match self.get_mut() {
                Self::Server(pipe) => Pin::new(pipe).poll_write(cx, buf),
                Self::Client(pipe) => Pin::new(pipe).poll_write(cx, buf),
            }
        }

        fn poll_flush(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
            match self.get_mut() {
                Self::Server(pipe) => Pin::new(pipe).poll_flush(cx),
                Self::Client(pipe) => Pin::new(pipe).poll_flush(cx),
            }
        }

        fn poll_shutdown(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
            match self.get_mut() {
                Self::Server(pipe) => Pin::new(pipe).poll_shutdown(cx),
                Self::Client(pipe) => Pin::new(pipe).poll_shutdown(cx),
            }
        }
    }

    /// A client of a pipe for code outside the runtime.
    #[derive(Debug)]
    pub struct BlockingStream {
        pipe: std::fs::File,
        timeout: Option<Duration>,
    }

    impl BlockingStream {
        pub fn connect(path: impl AsRef<Path>) -> io::Result<Self> {
            let name = pipe_name(path.as_ref());
            let start = Instant::now();
            loop {
                match std::fs::OpenOptions::new()
                    .read(true)
                    .write(true)
                    .open(&name)
                {
                    Ok(pipe) => {
                        return Ok(Self {
                            pipe,
                            timeout: None,
                        });
                    }
                    Err(err)
                        if err.raw_os_error() == Some(PIPE_BUSY)
                            && start.elapsed() < BUSY_LIMIT =>
                    {
                        std::thread::sleep(BUSY_WAIT);
                    }
                    Err(err) => return Err(err),
                }
            }
        }

        /// What is written to these pipes is small and fits their buffer, so writes are not
        /// timed.
        pub fn set_write_timeout(&mut self, _: Option<Duration>) -> io::Result<()> {
            Ok(())
        }

        pub fn set_read_timeout(&mut self, timeout: Option<Duration>) -> io::Result<()> {
            self.timeout = timeout;
            Ok(())
        }
    }

    impl Read for BlockingStream {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            let Some(timeout) = self.timeout else {
                return self.pipe.read(buf);
            };
            // A pipe read cannot be given a timeout: another thread reads, and is left
            // behind if it takes too long.
            let mut pipe = self.pipe.try_clone()?;
            let len = buf.len();
            let (tx, rx) = mpsc::channel();
            std::thread::spawn(move || {
                let mut chunk = vec![0; len];
                let read = pipe.read(&mut chunk).map(|n| {
                    chunk.truncate(n);
                    chunk
                });
                let _ = tx.send(read);
            });
            let chunk = rx
                .recv_timeout(timeout)
                .map_err(|_| io::Error::from(io::ErrorKind::TimedOut))??;
            buf[..chunk.len()].copy_from_slice(&chunk);
            Ok(chunk.len())
        }
    }

    impl Write for BlockingStream {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            self.pipe.write(buf)
        }

        fn flush(&mut self) -> io::Result<()> {
            // Flushing a pipe waits for the other side to read it all; writes are not
            // buffered here.
            Ok(())
        }
    }
}

pub mod process {
    use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};
    use tokio::process::Command;

    /// `CREATE_NEW_PROCESS_GROUP`.
    const NEW_GROUP: u32 = 0x0200;

    /// Starts `command` apart from the daemon's Ctrl-C group.
    pub fn own_group(command: &mut Command) -> &mut Command {
        command.creation_flags(NEW_GROUP)
    }

    /// Every process, with what `kind` asks of each; `None` if they cannot be listed.
    fn processes(kind: ProcessRefreshKind) -> Option<System> {
        let mut system = System::new().ok()?;
        system.refresh_processes_specifics(ProcessesToUpdate::All, true, kind);
        Some(system)
    }

    /// Stops `pid`. Without `force` it is asked to: `taskkill` without `/F` closes its
    /// windows, so a program with one can exit by itself. A console program without a window
    /// cannot be asked, so it runs until the caller comes back with `force`.
    pub fn stop(pid: u32, force: bool) {
        if !force {
            use std::os::windows::process::CommandExt;
            const NO_WINDOW: u32 = 0x0800_0000;
            let _ = std::process::Command::new("taskkill")
                .args(["/PID", &pid.to_string()])
                .creation_flags(NO_WINDOW)
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .status();
            return;
        }
        if let Some(system) = processes(ProcessRefreshKind::nothing())
            && let Some(process) = system.process(Pid::from_u32(pid))
        {
            process.kill();
        }
    }

    /// The other processes whose environment has the `entry` `NAME=value`. Those of other
    /// users cannot be read and are skipped.
    pub fn with_env(entry: &str) -> Vec<u32> {
        let kind = ProcessRefreshKind::nothing().with_environ(UpdateKind::Always);
        let Some(system) = processes(kind) else {
            return Vec::new();
        };
        system
            .processes()
            .iter()
            .filter(|(pid, process)| {
                pid.as_u32() != std::process::id()
                    && process.environ().iter().any(|var| var == entry)
            })
            .map(|(pid, _)| pid.as_u32())
            .collect()
    }

    /// Only macOS, which this is not, has user ids in its service names.
    pub fn uid() -> u32 {
        0
    }

    /// Windows cannot replace a running process.
    pub fn replace(_: &mut std::process::Command) -> std::io::Error {
        std::io::ErrorKind::Unsupported.into()
    }

    /// Ends `pid` and everything it started.
    pub fn kill_tree(pid: u32) {
        let Some(system) = processes(ProcessRefreshKind::nothing()) else {
            return;
        };
        let mut tree = vec![Pid::from_u32(pid)];
        let mut at = 0;
        while at < tree.len() {
            let parent = tree[at];
            tree.extend(
                system
                    .processes()
                    .iter()
                    .filter(|(child, process)| {
                        process.parent() == Some(parent) && !tree.contains(child)
                    })
                    .map(|(child, _)| *child)
                    .collect::<Vec<_>>(),
            );
            at += 1;
        }
        for pid in tree {
            if let Some(process) = system.process(pid) {
                process.kill();
            }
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
    if_addrs::get_if_addrs()
        .unwrap_or_default()
        .into_iter()
        .map(|interface| Interface {
            up: true,
            loopback: interface.is_loopback(),
            ip: interface.ip(),
            name: interface.name,
        })
        .collect()
}

pub fn host_name() -> Option<String> {
    std::env::var("COMPUTERNAME").ok()
}

/// The total and free bytes of the volume `dir` is on.
pub fn disk_space(dir: &Path) -> io::Result<(u64, u64)> {
    Ok((fs4::total_space(dir)?, fs4::available_space(dir)?))
}

/// The shell and its flag that run a command line: Git for Windows' `sh`, which repositories'
/// scripts are written for, else `cmd`.
pub fn shell() -> (std::ffi::OsString, &'static str) {
    let on_path = std::env::var_os("PATH").and_then(|path| {
        std::env::split_paths(&path)
            .map(|dir| dir.join("sh.exe"))
            .find(|sh| sh.is_file())
    });
    let with_git = || {
        let programs = std::env::var_os("ProgramFiles")?;
        Some(Path::new(&programs).join(r"Git\bin\sh.exe")).filter(|sh| sh.is_file())
    };
    match on_path.or_else(with_git) {
        Some(sh) => (sh.into(), "-c"),
        None => ("cmd".into(), "/C"),
    }
}

/// The read end of `pipe`, to read without blocking the runtime.
pub fn async_pipe(pipe: std::io::PipeReader) -> io::Result<tokio::fs::File> {
    let handle = std::os::windows::io::OwnedHandle::from(pipe);
    Ok(tokio::fs::File::from_std(File::from(handle)))
}

/// Resolves when the console closes or the system shuts down.
pub fn terminate_signal() -> io::Result<impl Future<Output = ()>> {
    let mut close = tokio::signal::windows::ctrl_close()?;
    let mut shutdown = tokio::signal::windows::ctrl_shutdown()?;
    Ok(async move {
        tokio::select! {
            _ = close.recv() => {}
            _ = shutdown.recv() => {}
        }
    })
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use super::fs::{from_client_path, to_client_path};

    #[test]
    fn a_drive_is_written_as_git_bash_writes_it() {
        assert_eq!(
            from_client_path(Path::new("/d/Work/Projects")),
            PathBuf::from(r"D:\Work\Projects")
        );
        assert_eq!(from_client_path(Path::new("/c")), PathBuf::from(r"C:\"));
        assert_eq!(from_client_path(Path::new("~/x")), PathBuf::from("~/x"));
        assert_eq!(
            from_client_path(Path::new(r"D:\Work")),
            PathBuf::from(r"D:\Work")
        );
        assert_eq!(
            to_client_path(Path::new(r"D:\Work\Projects")),
            "/d/Work/Projects"
        );
        assert_eq!(to_client_path(Path::new(r"C:\")), "/c");
    }
}
