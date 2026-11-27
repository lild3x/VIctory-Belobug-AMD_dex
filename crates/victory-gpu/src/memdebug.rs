//! Memory lines for any build, a plain one on Windows too
//! (`VICTORY_MEM_DEBUG=1`: to the standard error; any other value but 0:
//! appended to the file of that name). Off by default: then each hook is
//! one load of a flag, and counters move only where something failed.
//!
//! Every line is `victory-mem t=<ms since the process started> <kind>`
//! and `key=value` fields without spaces, whatever `VICTORY_LOG` lets
//! through (`tools/mem-report.py` reads them). Kinds: `switches` (once),
//! `phase`, `fail`, `tiled`, `window`, `buffer`, `fallback`, `tick`
//! (every 5 s, [`tick`]).

mod count;
mod process;
mod switches;
pub(crate) use switches::kept;
mod tick;
pub(crate) use count::{
    BUFFERS_CAPPED, Site, TILED, WINDOWS, buffer_capped, cut_failed, failed, tiled, window,
};
pub(crate) use tick::tick;

use std::io::Write;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};

/// Where the lines go.
#[derive(Debug, PartialEq, Eq)]
enum Sink {
    Off,
    Stderr,
    File(String),
}

fn sink_of(value: Option<&str>) -> Sink {
    match value.map(str::trim) {
        None | Some("" | "0") => Sink::Off,
        Some("1") => Sink::Stderr,
        Some(path) => Sink::File(path.to_owned()),
    }
}

type Out = Mutex<Box<dyn Write + Send>>;

fn out() -> Option<&'static Out> {
    static OUT: OnceLock<Option<Out>> = OnceLock::new();
    OUT.get_or_init(|| {
        let to: Box<dyn Write + Send> = match sink_of(std::env::var("VICTORY_MEM_DEBUG").ok().as_deref()) {
            Sink::Off => return None,
            Sink::Stderr => Box::new(std::io::stderr()),
            Sink::File(path) => match std::fs::OpenOptions::new().create(true).append(true).open(&path) {
                Ok(file) => Box::new(file),
                Err(e) => {
                    tracing::warn!(error = %e, path, "VICTORY_MEM_DEBUG: that file cannot be written; to the standard error");
                    Box::new(std::io::stderr())
                }
            },
        };
        Some(Mutex::new(to))
    })
    .as_ref()
}

/// Whether the lines are written (`VICTORY_MEM_DEBUG`).
pub(crate) fn on() -> bool {
    out().is_some()
}

/// Writes one line of `kind` with `fields`, if [`on`].
pub(crate) fn line(kind: &str, fields: std::fmt::Arguments<'_>) {
    let Some(out) = out() else {
        return;
    };
    let text = format!("victory-mem t={} {kind} {fields}\n", since_start_ms());
    switches::keep(kind, &text);
    let mut to = out.lock().unwrap_or_else(|e| e.into_inner());
    let _ = to.write_all(text.as_bytes());
    let _ = to.flush();
}

/// Milliseconds since the process was made (the system's own moment of it,
/// so the loader's time counts too).
pub(crate) fn since_start_ms() -> u64 {
    use windows_sys::Win32::Foundation::FILETIME;
    use windows_sys::Win32::System::SystemInformation::GetSystemTimePreciseAsFileTime;
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};
    static START: OnceLock<u64> = OnceLock::new();
    let ticks = |f: FILETIME| (u64::from(f.dwHighDateTime) << 32) | u64::from(f.dwLowDateTime);
    let now = || {
        let mut f = FILETIME {
            dwLowDateTime: 0,
            dwHighDateTime: 0,
        };
        // SAFETY: one structure to fill.
        unsafe { GetSystemTimePreciseAsFileTime(&mut f) };
        ticks(f)
    };
    let start = *START.get_or_init(|| {
        let mut t = [FILETIME {
            dwLowDateTime: 0,
            dwHighDateTime: 0,
        }; 4];
        let [a, b, c, d] = &mut t;
        // SAFETY: our own process and four structures to fill.
        let ok = unsafe { GetProcessTimes(GetCurrentProcess(), a, b, c, d) } != 0;
        if ok { ticks(t[0]) } else { now() }
    });
    now().saturating_sub(start) / 10_000
}

/// Moments of the start, each said once ([`phase`]).
#[derive(Clone, Copy)]
pub(crate) enum Phase {
    Device,
    ShaderCache,
    PipelineLibrary,
    PipelinesMade,
    FirstFrame,
    World,
}

const PHASES: [&str; 6] = [
    "device",
    "shader_cache",
    "pipeline_library",
    "pipelines_made",
    "first_frame",
    "draws_500",
];

/// The phases said so far (a bit each).
static SAID: AtomicU64 = AtomicU64::new(0);

/// Whether `phase` is said now: the first time it is asked.
fn first_time(said: &AtomicU64, phase: Phase) -> bool {
    let bit = 1u64 << phase as u32;
    said.load(Ordering::Relaxed) & bit == 0 && said.fetch_or(bit, Ordering::Relaxed) & bit == 0
}

/// Says `phase` the first time it is reached.
pub(crate) fn phase(phase: Phase) {
    if on() && first_time(&SAID, phase) {
        line("phase", format_args!("name={}", PHASES[phase as usize]));
        // At the start, before the title runs: the switches the variables
        // alone decide, in case the run ends before its first frame.
        if matches!(phase, Phase::ShaderCache) {
            switches::early();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_switch_names_where_the_lines_go() {
        assert_eq!(sink_of(None), Sink::Off);
        assert_eq!(sink_of(Some("0")), Sink::Off);
        assert_eq!(sink_of(Some(" ")), Sink::Off);
        assert_eq!(sink_of(Some("1")), Sink::Stderr);
        assert_eq!(
            sink_of(Some(r"C:\logs\mem.txt")),
            Sink::File(r"C:\logs\mem.txt".into())
        );
    }

    #[test]
    fn a_phase_is_said_once() {
        let said = AtomicU64::new(0);
        assert!(first_time(&said, Phase::Device));
        assert!(!first_time(&said, Phase::Device));
        assert!(first_time(&said, Phase::World));
    }
}
