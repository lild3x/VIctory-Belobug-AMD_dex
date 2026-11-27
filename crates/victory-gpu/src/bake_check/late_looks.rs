//! The frames of [`super`]'s late check: what the submissions of their bake
//! lists found, the looks 2, 8 and 30 frames later on a thread of their own
//! (off the threads that submit and present: a look there would stretch
//! the frames it measures), and the two lines of each frame.

use std::collections::BTreeMap;
use std::sync::Mutex;

use super::{Got, Noted, changed};

/// Frames after a bake's frame at which its slots are looked at again.
const AFTER: [u64; 3] = [2, 8, 30];

/// What one frame's bake lists found.
#[derive(Default)]
pub(super) struct Late {
    recorded: u64,
    submitted: u64,
    slots: Vec<Noted>,
    changed: Vec<Noted>,
    unlooked: u64,
    us: u64,
    /// Found changed at each of [`AFTER`], with the microseconds taken.
    after: [Option<Vec<Noted>>; 3],
    after_us: u64,
    said: bool,
}

impl Late {
    /// A submission looked at `slots` and found `changed`.
    pub(super) fn add(&mut self, slots: Vec<Noted>, changed: Vec<Noted>, unlooked: u64, us: u64) {
        self.submitted += 1;
        self.unlooked += unlooked;
        self.us += us;
        let known =
            |set: &Vec<Noted>, n: &Noted| set.iter().any(|m| (m.heap, m.slot) == (n.heap, n.slot));
        for n in changed {
            if !known(&self.changed, &n) {
                self.changed.push(n);
            }
        }
        for n in slots {
            if !known(&self.slots, &n) {
                self.slots.push(n);
            }
        }
    }

    /// The line of the frame's submissions.
    pub(super) fn line(&self, frame: u64) -> String {
        format!(
            "bake check: late frame={frame} bake_lists={} submitted={} slots={} ({}) changed_before_submission={} ({}) unlooked={} first=[{}] ms={:.1}",
            self.recorded,
            self.submitted,
            self.slots.len(),
            kinds(&self.slots),
            self.changed.len(),
            kinds(&self.changed),
            self.unlooked,
            first(&self.changed),
            self.us as f64 / 1e3
        )
    }

    /// The line of the looks after, once all are done.
    pub(super) fn line_after(&self, frame: u64) -> Option<String> {
        let [Some(a), Some(b), Some(c)] = &self.after else {
            return None;
        };
        Some(format!(
            "bake check: late_after frame={frame} slots={} changed_after_2={} ({}) changed_after_8={} ({}) changed_after_30={} ({}) first_after_30=[{}] ms={:.1}",
            self.slots.len(),
            a.len(),
            kinds(a),
            b.len(),
            kinds(b),
            c.len(),
            kinds(c),
            first(c),
            self.after_us as f64 / 1e3
        ))
    }
}

/// How the slots of `set` have their bytes, and of them those noted in the
/// pass before a bake.
fn kinds(set: &[Noted]) -> String {
    let count = |got: Got| set.iter().filter(|n| n.got == got).count();
    format!(
        "in_place={} listed={} ahead={} bake_pass={}",
        count(Got::InPlace),
        count(Got::Listed),
        count(Got::Ahead),
        set.iter().filter(|n| n.baking).count()
    )
}

/// The first slots of `set`: index, how (`i`n place, `l`isted, `a`head),
/// memory and the frame noted.
fn first(set: &[Noted]) -> String {
    let one = |n: &Noted| {
        let got = match n.got {
            Got::InPlace => 'i',
            Got::Listed => 'l',
            Got::Ahead => 'a',
        };
        format!("{}{got}@{:#x}+{:#x}/f{}", n.slot, n.at, n.len, n.frame)
    };
    set.iter().take(6).map(one).collect::<Vec<_>>().join(" ")
}

static FRAMES: Mutex<BTreeMap<u64, Late>> = Mutex::new(BTreeMap::new());

fn frames() -> std::sync::MutexGuard<'static, BTreeMap<u64, Late>> {
    FRAMES.lock().unwrap_or_else(|e| e.into_inner())
}

/// A list with bake draws of `frame` was recorded.
pub(super) fn recorded(frame: u64) {
    frames().entry(frame).or_default().recorded += 1;
    start();
}

/// A list with bake draws of `frame` was submitted ([`Late::add`]).
pub(super) fn submitted(
    frame: u64,
    slots: Vec<Noted>,
    changed: Vec<Noted>,
    unlooked: u64,
    took: std::time::Duration,
) {
    let us = took.as_micros() as u64;
    frames()
        .entry(frame)
        .or_default()
        .add(slots, changed, unlooked, us);
}

/// The thread of the looks after, made on first use.
fn start() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let made = std::thread::Builder::new()
            .name("bake late looks".into())
            .spawn(|| {
                loop {
                    std::thread::sleep(std::time::Duration::from_millis(100));
                    tick(crate::frame::current());
                }
            });
        if made.is_err() {
            tracing::warn!("bake check: no thread for the late looks");
        }
    });
}

/// At frame `now`: the lines of closed frames, the looks that are due.
fn tick(now: u64) {
    let mut due = Vec::new();
    for (&frame, late) in frames().iter_mut() {
        if frame + 1 < now && !late.said {
            late.said = true;
            tracing::info!("{}", late.line(frame));
        }
        let stage = (0..AFTER.len()).find(|&s| late.after[s].is_none() && now >= frame + AFTER[s]);
        if let Some(stage) = stage.filter(|_| late.submitted > 0) {
            due.push((frame, stage, late.slots.clone()));
        }
    }
    for (frame, stage, slots) in due {
        let began = std::time::Instant::now();
        let (found, _) = changed(
            &slots,
            crate::texture::fingerprint,
            std::time::Duration::MAX,
        );
        let us = began.elapsed().as_micros() as u64;
        if let Some(late) = frames().get_mut(&frame) {
            late.after[stage] = Some(found);
            late.after_us += us;
        }
    }
    let mut frames = frames();
    frames.retain(|&frame, late| match late.line_after(frame) {
        Some(line) => {
            tracing::info!("{line}");
            false
        }
        None => late.submitted > 0 || frame + 60 >= now,
    });
}
