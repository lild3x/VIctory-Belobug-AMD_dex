//! Crash reports in the session's folder (`VICTORY_CRASH_DIR`, which
//! `start.cmd` makes): `crash-<pid>.txt` when a panic, an exception nobody
//! handles or a lost card ends the run, `hang-<pid>-<n>.txt` when frames
//! stop. Without the folder no new file is written (the old `crashes.log`
//! and the console still have the crash); `VICTORY_CRASH_LOG=0` turns all
//! of it off. The format is [`text`]'s.

mod file;
mod place;
mod report;
pub mod text;
mod threads;
mod writer;

use std::fmt;
use std::path::PathBuf;
use std::sync::OnceLock;

pub use report::{append, fatal, hang};
pub(crate) use report::{exception, panic};
pub use text::Kind;

/// What [`install`] found.
struct Setup {
    /// The session's folder, when reports are on and it is given.
    dir: Option<PathBuf>,
    /// `crash-<pid>.txt` in it, NUL-terminated UTF-16, made ahead of any
    /// crash (a crash may come with the heap broken).
    crash: Vec<u16>,
    /// The run's `VICTORY_*` variables, a line each, as they were at the start.
    variables: String,
}

static SETUP: OnceLock<Setup> = OnceLock::new();

/// The layer's last calls, by the crate that keeps them: writes them, the
/// thread named first, and with `true` every thread's in full.
pub type CallsWriter = fn(&mut dyn fmt::Write, u32, bool) -> fmt::Result;
/// The card's state as last seen.
pub type CardWriter = fn(&mut dyn fmt::Write) -> fmt::Result;

static CALLS: OnceLock<CallsWriter> = OnceLock::new();
static CARD: OnceLock<CardWriter> = OnceLock::new();

/// Reads `VICTORY_CRASH_LOG` and `VICTORY_CRASH_DIR`, once, before title
/// code runs.
pub fn install() {
    SETUP.get_or_init(|| {
        let on = text::switched_on(std::env::var("VICTORY_CRASH_LOG").ok().as_deref());
        let dir = std::env::var_os("VICTORY_CRASH_DIR")
            .filter(|d| on && !d.is_empty())
            .map(PathBuf::from);
        let crash = dir
            .as_ref()
            .map(|d| file::wide(&d.join(text::report_name(Kind::Exception, std::process::id(), 0))))
            .unwrap_or_default();
        report::CRASH.prepare();
        report::HANG.prepare();
        Setup {
            dir,
            crash,
            variables: variables(),
        }
    });
}

/// The `VICTORY_*` (and `RUST_LOG`) variables, sorted, a line each.
fn variables() -> String {
    let mut vars: Vec<String> = std::env::vars_os()
        .map(|(n, v)| {
            (
                n.to_string_lossy().into_owned(),
                v.to_string_lossy().into_owned(),
            )
        })
        .filter(|(n, _)| n.starts_with("VICTORY_") || n == "RUST_LOG")
        .map(|(n, v)| format!("{n}={v}\n"))
        .collect();
    vars.sort();
    vars.concat()
}

/// The session's folder, when reports are written there.
pub fn dir() -> Option<&'static std::path::Path> {
    SETUP.get()?.dir.as_deref()
}

/// Sets who writes the `calls` section.
pub fn add_calls(writer: CallsWriter) {
    let _ = CALLS.set(writer);
}

/// Sets who writes the `card` section.
pub fn add_card(writer: CardWriter) {
    let _ = CARD.set(writer);
}

#[cfg(test)]
mod tests;
