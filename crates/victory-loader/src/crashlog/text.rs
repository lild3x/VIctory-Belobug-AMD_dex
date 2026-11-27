//! The crash report's text, written without the heap: a crash may come
//! while another thread holds the heap's lock, or with the heap broken.
//!
//! A report starts with one line, `victory-crash kind=<kind> pid=… thread=…
//! t_ms=… key=value …`, and goes on in sections, each under a line
//! `== <name> ==` (`what`, `where`, `registers`, `stack`, `calls`, `card`,
//! `threads`): what `tools/` reads back.

use std::fmt::{self, Write};

/// What ended (or stopped) the run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// A panic of ours.
    Panic,
    /// An exception nobody handled, in our code or the title's.
    Exception,
    /// The host GPU's device was removed (the card was lost).
    DeviceRemoved,
    /// No frame for a while; the run goes on.
    Hang,
    /// A guard of ours or of the title's ended the run.
    Watchdog,
}

impl Kind {
    /// The kind as the first line names it.
    pub fn name(self) -> &'static str {
        match self {
            Kind::Panic => "panic",
            Kind::Exception => "exception",
            Kind::DeviceRemoved => "device-removed",
            Kind::Hang => "hang",
            Kind::Watchdog => "watchdog",
        }
    }
}

/// Writes the report's first line.
pub fn header<W: Write + ?Sized>(
    out: &mut W,
    kind: Kind,
    pid: u32,
    thread: u32,
    t_ms: u64,
    fields: &[(&str, &dyn fmt::Display)],
) -> fmt::Result {
    write!(
        out,
        "victory-crash kind={} pid={pid} thread={thread} t_ms={t_ms}",
        kind.name()
    )?;
    for (key, value) in fields {
        write!(out, " {key}=")?;
        write!(OneWord(&mut *out), "{value}")?;
    }
    out.write_char('\n')
}

/// Writes through to `W` with spaces and `=` as `_`, so a value stays one field.
struct OneWord<'a, W: Write + ?Sized>(&'a mut W);

impl<W: Write + ?Sized> Write for OneWord<'_, W> {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        for c in s.chars() {
            self.0.write_char(if c.is_whitespace() || c == '=' {
                '_'
            } else {
                c
            })?;
        }
        Ok(())
    }
}

/// Starts a section.
pub fn section<W: Write + ?Sized>(out: &mut W, name: &str) -> fmt::Result {
    write!(out, "\n== {name} ==\n")
}

/// The report's file name in the session's folder: `crash-<pid>.txt`, or
/// `hang-<pid>-<n>.txt` for the `n`th hang of the run.
pub fn report_name(kind: Kind, pid: u32, n: u32) -> String {
    match kind {
        Kind::Hang => format!("hang-{pid}-{n}.txt"),
        _ => format!("crash-{pid}.txt"),
    }
}

/// The minidump's file name.
pub fn dump_name(pid: u32) -> String {
    format!("crash-{pid}.dmp")
}

/// Whether `VICTORY_CRASH_LOG` leaves the reports on: only `0` turns them off.
pub fn switched_on(value: Option<&str>) -> bool {
    value.is_none_or(|v| v.trim() != "0")
}

/// Whether `VICTORY_CALLS_TITLE` asks for the title's calls into our
/// modules to be kept: only `1` does (they cost every call a stub).
pub fn title_calls_on(value: Option<&str>) -> bool {
    value.is_some_and(|v| v.trim() == "1")
}

/// Seconds without a frame that count as a hang (`VICTORY_HANG_SECONDS`,
/// 20 by default); `None` with `0`: hangs are not looked for.
pub fn hang_seconds(value: Option<&str>) -> Option<u64> {
    match value.and_then(|v| v.trim().parse::<u64>().ok()) {
        Some(0) => None,
        Some(n) => Some(n),
        None => Some(20),
    }
}

/// A name for an exception code (Windows' `EXCEPTION_*`, MSVC's throw).
pub fn exception_name(code: u32) -> &'static str {
    match code {
        0xC000_0005 => "access violation",
        0xC000_001D => "illegal instruction",
        0xC000_0096 => "privileged instruction",
        0xC000_0094 => "integer divide by zero",
        0xC000_00FD => "stack overflow",
        0xC000_0409 => "stack buffer overrun (fast fail)",
        0xC000_0374 => "heap corruption",
        0xC000_0006 => "in-page error (a file's page could not be read)",
        0x8000_0003 => "breakpoint (an assertion)",
        0xE06D_7363 => "C++ exception",
        _ => "exception",
    }
}

/// A `fmt::Write` into a fixed buffer, handed to `flush` whenever it fills
/// and at [`Sink::flush`]: no allocation, and nothing written is lost.
pub struct Sink<'a, F: FnMut(&[u8])> {
    buf: &'a mut [u8],
    len: usize,
    out: F,
}

impl<'a, F: FnMut(&[u8])> Sink<'a, F> {
    /// A sink over `buf` (at least one byte) that hands what it holds to `out`.
    pub fn new(buf: &'a mut [u8], out: F) -> Self {
        Sink { buf, len: 0, out }
    }

    /// Hands over what the buffer holds.
    pub fn flush(&mut self) {
        if self.len > 0 {
            (self.out)(&self.buf[..self.len]);
            self.len = 0;
        }
    }
}

/// A report being written: text, in sections.
pub trait Sections: Write {
    /// Hands over what is written so far, then starts the section `name`.
    fn section(&mut self, name: &str) -> fmt::Result;
}

impl<F: FnMut(&[u8])> Sections for Sink<'_, F> {
    fn section(&mut self, name: &str) -> fmt::Result {
        self.flush();
        section(self, name)
    }
}

impl<F: FnMut(&[u8])> Write for Sink<'_, F> {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        let mut rest = s.as_bytes();
        while !rest.is_empty() {
            if self.len == self.buf.len() {
                self.flush();
            }
            let n = rest.len().min(self.buf.len() - self.len);
            self.buf[self.len..self.len + n].copy_from_slice(&rest[..n]);
            self.len += n;
            rest = &rest[n..];
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "text_tests.rs"]
mod tests;
