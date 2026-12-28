//! herder itself, as herder-ck reaches it: `herder.exe` beside this program, run without a
//! console window, and whether its daemon answers.

use std::net::{SocketAddr, TcpStream};
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::{Command, Output};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};

/// Starts a program without a console window of its own.
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Where the daemon serves the web app; it answers there while it runs.
const WEB_APP: &str = "127.0.0.1:7449";

/// The folder herder-ck is installed in, which holds `herder.exe` and `web\` too.
pub fn install_dir() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(PathBuf::from))
        .unwrap_or_else(|| PathBuf::from("."))
}

/// `herder.exe` beside this program.
pub fn exe() -> PathBuf {
    install_dir().join("herder.exe")
}

/// Runs `herder.exe` with `args`, hidden, and waits for it.
pub fn run(args: &[&str]) -> Result<Output> {
    let output = Command::new(exe())
        .args(args)
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .with_context(|| format!("cannot run {}", exe().display()))?;
    Ok(output)
}

/// Runs `herder.exe` with `args`, failing with what it printed when it fails.
pub fn run_ok(args: &[&str]) -> Result<()> {
    let output = run(args)?;
    if !output.status.success() {
        let said = String::from_utf8_lossy(&output.stderr);
        let said = said.trim();
        bail!("herder {} failed: {said}", args.join(" "));
    }
    Ok(())
}

/// Whether herder's daemon answers now.
pub fn running() -> bool {
    let Ok(address) = WEB_APP.parse::<SocketAddr>() else { return false };
    TcpStream::connect_timeout(&address, Duration::from_millis(500)).is_ok()
}

/// Starts the daemon if it does not answer, through its Task Scheduler task, and waits up to
/// `wait` for it.
pub fn ensure_running(wait: Duration) -> Result<()> {
    if running() {
        return Ok(());
    }
    run_ok(&["service", "restart"]).or_else(|_| run_ok(&["service", "install"]))?;
    let started = Instant::now();
    while started.elapsed() < wait {
        if running() {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(500));
    }
    bail!("herder did not start; see the logs in %LOCALAPPDATA%\\herder\\logs")
}

/// Opens herder in an app window, signed in.
pub fn open_window() -> Result<()> {
    ensure_running(Duration::from_secs(30))?;
    run_ok(&["open"])
}

/// Opens a folder or web page with what Windows opens it with.
pub fn show(target: &str) {
    let _ = Command::new("explorer.exe").arg(target).spawn();
}

/// The folder herder logs to.
pub fn logs_dir() -> PathBuf {
    std::env::var_os("LOCALAPPDATA")
        .map_or_else(|| PathBuf::from("."), PathBuf::from)
        .join("herder")
        .join("logs")
}

/// herder-ck's own folder for what it keeps: its lock, and downloaded updates.
pub fn own_dir() -> PathBuf {
    let dir = std::env::var_os("LOCALAPPDATA")
        .map_or_else(std::env::temp_dir, PathBuf::from)
        .join("herder-ck");
    let _ = std::fs::create_dir_all(&dir);
    dir
}
