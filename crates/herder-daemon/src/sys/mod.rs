//! What the daemon asks of the operating system that Unix and Windows do differently. Each
//! side offers the same names, so callers need no `cfg` of their own.

#[cfg_attr(unix, path = "unix.rs")]
#[cfg_attr(windows, path = "windows.rs")]
mod platform;

pub use platform::*;
