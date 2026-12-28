//! The local terminal on Unix: raw bytes off the stdin descriptor, resizes by SIGWINCH.

use std::io::Write;
use std::os::fd::AsFd;
use std::time::Duration;

use tokio::signal::unix::{Signal, SignalKind, signal};

/// What stays set while stdin is read raw. Raw mode alone is enough here.
#[derive(Debug)]
pub struct RawMode;

impl RawMode {
    pub fn enter() -> Self {
        Self
    }
}

/// Waits up to `wait` for stdin to have something to read.
pub fn ready(wait: Duration) -> bool {
    let stdin = std::io::stdin();
    let mut fds = [nix::poll::PollFd::new(
        stdin.as_fd(),
        nix::poll::PollFlags::POLLIN,
    )];
    let timeout = nix::poll::PollTimeout::try_from(wait).unwrap_or(nix::poll::PollTimeout::MAX);
    matches!(nix::poll::poll(&mut fds, timeout), Ok(ready) if ready > 0)
}

/// Reads what stdin has, without waiting once [`ready`] said so.
pub fn read() -> Vec<u8> {
    // Read the descriptor itself: std's buffered stdin would keep bytes poll cannot see.
    let mut buf = [0u8; 16 * 1024];
    match nix::unistd::read(std::io::stdin().as_fd(), &mut buf) {
        Ok(read) => buf[..read].to_vec(),
        Err(_) => Vec::new(),
    }
}

/// The local terminal's size changes.
pub struct Resizes(Option<Signal>);

impl Resizes {
    pub fn new() -> Self {
        // Without the signal, resizes are just not forwarded.
        Self(signal(SignalKind::window_change()).ok())
    }

    /// Waits for the next change.
    pub async fn next(&mut self) {
        if let Some(winch) = self.0.as_mut()
            && winch.recv().await.is_some()
        {
            return;
        }
        std::future::pending().await
    }
}

/// Writes a terminal's output to the screen.
#[derive(Debug, Default)]
pub struct Screen;

impl Screen {
    pub fn write(&mut self, stdout: &mut impl Write, data: &[u8]) -> std::io::Result<()> {
        stdout.write_all(data)?;
        stdout.flush()
    }
}
