//! herder-ck: herder on Windows as an app. Started from the Start menu it opens herder in a
//! window of its own, signed in (`herder open`), and keeps a tray icon by the clock: whether
//! herder runs, Open, Restart, updates from herder-ck's GitHub releases, logs, the guide and
//! About. Started at login with `--background`, it only keeps the tray icon.
//!
//! herder itself, the daemon, runs as a Task Scheduler task whatever this does: closing the
//! window or quitting the tray icon stops no agent.
//!
//! herder-ck is a modified version of herder (https://github.com/herder-sh/herder) by Tomas
//! Achmedovas and contributors, under the Apache License 2.0.

#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(windows)]
mod app;
#[cfg(windows)]
mod herder;
#[cfg(windows)]
mod update;

#[cfg(windows)]
fn main() {
    app::main();
}

#[cfg(not(windows))]
fn main() {
    eprintln!("herder-ck is the Windows app of herder; elsewhere, run `herder` itself.");
    std::process::exit(1);
}
