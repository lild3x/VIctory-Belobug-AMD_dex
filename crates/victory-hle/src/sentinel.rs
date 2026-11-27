//! The run's guard. It hands the crash reports (`victory_loader::crashlog`)
//! the layer's last calls and the card, and once a second it looks for a
//! lost card that nothing ended the run on (the layer used to stand still
//! then, a frozen window and nothing said) and for frames that stopped
//! (`VICTORY_HANG_SECONDS`, 20 by default, 0 off: a hang report, the run
//! goes on). The title's own ends that are not a quit are reported too.

use std::fmt;
use std::sync::atomic::{AtomicU8, Ordering};
use std::time::Duration;

use victory_gpu::calls::{self, What};
use victory_loader::crashlog::{self, Kind};

/// Seconds a lost card is given to end the run by the usual way (the check
/// after each submission ends it at once).
const LOST_GRACE: u32 = 3;

/// How long a lost card's report waits for what the layer knows of the moment.
const CONTEXT_WAIT: Duration = Duration::from_secs(2);

/// Starts the guard, once, before title code runs.
pub fn start() {
    calls::clock::start();
    victory_loader::traced::set_recorder(calls::note_import);
    crashlog::add_calls(write_calls);
    crashlog::add_card(victory_gpu::write_card);
    if !calls::on() {
        return;
    }
    let started = std::thread::Builder::new()
        .name("VIctory guard".into())
        .spawn(guard);
    if let Err(e) = started {
        tracing::warn!(error = %e, "no guard thread: a lost card or a hang is not reported");
    }
}

fn write_calls(out: &mut dyn fmt::Write, thread: u32, full: bool) -> fmt::Result {
    if !victory_loader::traced::on() {
        writeln!(
            out,
            "title calls not kept (VICTORY_CALLS_TITLE=1 keeps them)"
        )?;
    }
    calls::write(out, thread, full, &victory_loader::traced::import_name)
}

/// Frames presented and seconds without one, and lost-card seconds,
/// from one look to the next.
#[derive(Default)]
struct Watch {
    lost_for: u32,
    frames: u64,
    still: u64,
    said: bool,
    hangs: u32,
}

/// Hang reports of a run at most.
const MOST_HANGS: u32 = 8;

fn guard() {
    let hang_after =
        crashlog::text::hang_seconds(std::env::var("VICTORY_HANG_SECONDS").ok().as_deref());
    let mut watch = Watch::default();
    loop {
        std::thread::sleep(Duration::from_secs(1));
        victory_gpu::refresh_card();
        watch.lost();
        if let Some(after) = hang_after {
            watch.frames(after);
        }
    }
}

impl Watch {
    /// A device removed for [`LOST_GRACE`] seconds ends the run.
    fn lost(&mut self) {
        match victory_gpu::device_lost() {
            Some(why) if self.lost_for >= LOST_GRACE => {
                crate::modules::d3d12x::host_gpu_failed(&format!(
                    "the host GPU device was removed ({why}) and nothing ended the run in {LOST_GRACE} s"
                ))
            }
            Some(_) => self.lost_for += 1,
            None => self.lost_for = 0,
        }
    }

    /// No new frame for `after` seconds, once the title has presented:
    /// a hang report, once until frames come again. The run goes on.
    fn frames(&mut self, after: u64) {
        let frames = victory_gpu::queue::presented();
        if frames == 0 || frames != self.frames {
            (self.frames, self.still, self.said) = (frames, 0, false);
            return;
        }
        self.still += 1;
        if self.still < after || self.said || self.hangs >= MOST_HANGS {
            return;
        }
        (self.said, self.hangs) = (true, self.hangs + 1);
        let what = format!(
            "no frame for {} s (VICTORY_HANG_SECONDS={after}); the last was frame {frames}; the run goes on",
            self.still
        );
        match crashlog::hang(&what) {
            Some(report) => eprintln!(
                "VIctory: {what}: every thread's stack is in {}",
                report.display()
            ),
            None => eprintln!("VIctory: {what}"),
        }
    }
}

/// The title ends itself other than by quitting (abort, terminate, an
/// invalid parameter, a non-zero exit or `TerminateProcess`): the report,
/// kind `watchdog`, with its stack and the last calls, and the line that
/// says where it is. The caller then ends the process as before.
pub(crate) fn title_ends(how: &str, code: u32) {
    calls::note(What::TitleExit, 0, [u64::from(code), 0, 0]);
    let what = format!("the title ended itself: {how}, code {code:#x}");
    if let Some(report) = crashlog::fatal(Kind::Watchdog, &what) {
        eprintln!("VIctory: {what}; the report is {}", report.display());
    }
}

/// Writes the report of a host GPU failure (the card lost, or a call of
/// ours it refused for good) and says where it is; the caller ends the run.
/// The report needs no lock; what the layer knows of the moment (which
/// takes locks a stuck thread may hold) is added after it, if it comes in
/// [`CONTEXT_WAIT`]. A second caller waits for the first's report.
pub(crate) fn gpu_failed(what: &str) {
    static STATE: AtomicU8 = AtomicU8::new(0);
    if STATE.swap(1, Ordering::AcqRel) != 0 {
        let since = std::time::Instant::now();
        while STATE.load(Ordering::Acquire) != 2 && since.elapsed() < CONTEXT_WAIT * 2 {
            std::thread::sleep(Duration::from_millis(50));
        }
        return;
    }
    calls::note(What::DeviceLost, 0, [0; 3]);
    let lost = victory_gpu::device_lost();
    let kind = if lost.is_some() {
        Kind::DeviceRemoved
    } else {
        Kind::Exception
    };
    let mut text = format!("host GPU failure: {what}");
    if let Some(why) = &lost {
        text.push_str(&format!("\nthe device was removed: {why}"));
    }
    let report = crashlog::fatal(kind, &text);
    if lost.is_some() {
        let (tx, rx) = std::sync::mpsc::channel();
        let _ = std::thread::Builder::new()
            .name("VIctory lost card".into())
            .spawn(move || tx.send(victory_gpu::lost_context()));
        let context = rx.recv_timeout(CONTEXT_WAIT);
        let context = context.unwrap_or_else(|_| "(not learnt in time: a lock was held)".into());
        crashlog::append("context", &context);
    }
    let said = match kind {
        Kind::DeviceRemoved => "the graphics card was lost (device removed): the run ends",
        _ => "the host GPU failed: the run ends",
    };
    match report {
        Some(report) => eprintln!("VIctory: {said}; the report is {}", report.display()),
        None => eprintln!("VIctory: {said}"),
    }
    STATE.store(2, Ordering::Release);
}
