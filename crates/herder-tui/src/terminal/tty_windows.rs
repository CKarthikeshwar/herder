//! The local terminal on Windows. While stdin is read raw the console is in virtual terminal
//! input mode, so keys arrive as the byte sequences a Unix terminal sends, which is what the
//! daemon's PTY expects. Resizes are found by looking at the size now and then.

use std::io::Write;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use crossterm_winapi::{Console, ConsoleMode, Handle, InputRecord};
use ratatui::crossterm::terminal::size;

/// `ENABLE_VIRTUAL_TERMINAL_INPUT`.
const VIRTUAL_TERMINAL_INPUT: u32 = 0x0200;

/// `VK_MENU`, the Alt key, whose release carries a character typed by its number.
const ALT: u16 = 0x12;

/// How often [`ready`] looks for input, and [`Resizes`] at the size.
const INPUT_POLL: Duration = Duration::from_millis(5);
const SIZE_POLL: Duration = Duration::from_millis(200);

/// A high surrogate whose other half is not read yet.
static HIGH_SURROGATE: Mutex<Option<u16>> = Mutex::new(None);

/// Virtual terminal input mode, until dropped.
#[derive(Debug)]
pub struct RawMode(Option<u32>);

fn input_mode() -> std::io::Result<ConsoleMode> {
    Ok(ConsoleMode::from(Handle::current_in_handle()?))
}

impl RawMode {
    pub fn enter() -> Self {
        let previous = input_mode().and_then(|console| {
            let mode = console.mode()?;
            console.set_mode(mode | VIRTUAL_TERMINAL_INPUT)?;
            Ok(mode)
        });
        // Without a console, typing is not forwarded anyway.
        Self(previous.ok())
    }
}

impl Drop for RawMode {
    fn drop(&mut self) {
        if let Some(mode) = self.0 {
            let _ = input_mode().and_then(|console| console.set_mode(mode));
        }
    }
}

fn console() -> std::io::Result<Console> {
    Ok(Console::from(Handle::current_in_handle()?))
}

/// Waits up to `wait` for the console to have input events.
pub fn ready(wait: Duration) -> bool {
    let start = Instant::now();
    loop {
        let waiting = console().and_then(|console| console.number_of_console_input_events());
        if matches!(waiting, Ok(events) if events > 0) {
            return true;
        }
        let left = wait.saturating_sub(start.elapsed());
        // Sleep out the wait without a console too, so the caller does not spin.
        if left.is_zero() {
            return false;
        }
        std::thread::sleep(left.min(INPUT_POLL));
    }
}

/// Reads the characters typed, as UTF-8, without waiting. Other events are dropped.
pub fn read() -> Vec<u8> {
    let Ok(records) = console().and_then(|console| console.read_console_input()) else {
        return Vec::new();
    };
    let mut units = Vec::new();
    for record in records {
        if let InputRecord::KeyEvent(key) = record
            && key.u_char != 0
            && (key.key_down || key.virtual_key_code == ALT)
        {
            units.extend(std::iter::repeat_n(
                key.u_char,
                usize::from(key.repeat_count.max(1)),
            ));
        }
    }
    let mut high = HIGH_SURROGATE
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    decode(&mut high, units)
}

/// UTF-16 `units` as UTF-8, keeping a trailing high surrogate in `high` for the next call.
fn decode(high: &mut Option<u16>, mut units: Vec<u16>) -> Vec<u8> {
    if let Some(first) = high.take() {
        units.insert(0, first);
    }
    if let Some(&last) = units.last()
        && (0xd800..0xdc00).contains(&last)
    {
        *high = units.pop();
    }
    String::from_utf16_lossy(&units).into_bytes()
}

/// The local terminal's size changes.
pub struct Resizes((u16, u16));

impl Resizes {
    pub fn new() -> Self {
        Self(size().unwrap_or((80, 24)))
    }

    /// Waits for the next change.
    pub async fn next(&mut self) {
        loop {
            tokio::time::sleep(SIZE_POLL).await;
            if let Ok(now) = size()
                && now != self.0
            {
                self.0 = now;
                return;
            }
        }
    }
}

/// Writes a terminal's output to the screen. The Windows console takes UTF-8 only, so bytes
/// that are not are replaced, and a character split between two writes waits for its rest.
#[derive(Debug, Default)]
pub struct Screen(Vec<u8>);

impl Screen {
    pub fn write(&mut self, stdout: &mut impl Write, data: &[u8]) -> std::io::Result<()> {
        self.0.extend_from_slice(data);
        let mut text = String::with_capacity(self.0.len());
        let mut done = 0;
        for chunk in self.0.utf8_chunks() {
            text.push_str(chunk.valid());
            done += chunk.valid().len();
            let invalid = chunk.invalid();
            if invalid.is_empty() {
                continue;
            }
            // An unfinished character at the very end is not invalid yet.
            let unfinished = done + invalid.len() == self.0.len()
                && std::str::from_utf8(invalid).is_err_and(|err| err.error_len().is_none());
            if !unfinished {
                text.push(char::REPLACEMENT_CHARACTER);
                done += invalid.len();
            }
        }
        self.0.drain(..done);
        stdout.write_all(text.as_bytes())?;
        stdout.flush()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_surrogate_pair_split_between_reads_is_one_character() {
        let units: Vec<u16> = "a😀".encode_utf16().collect();
        let mut high = None;
        assert_eq!(decode(&mut high, units[..2].to_vec()), b"a");
        assert_eq!(decode(&mut high, units[2..].to_vec()), "😀".as_bytes());
    }

    #[test]
    fn output_is_kept_utf8_across_writes() {
        let mut screen = Screen::default();
        let mut out = Vec::new();
        let smile = "😀".as_bytes();
        screen.write(&mut out, &smile[..3]).unwrap();
        assert!(out.is_empty());
        screen.write(&mut out, &smile[3..]).unwrap();
        screen.write(&mut out, b"\xffz").unwrap();
        assert_eq!(out, "😀\u{fffd}z".as_bytes());
    }
}
