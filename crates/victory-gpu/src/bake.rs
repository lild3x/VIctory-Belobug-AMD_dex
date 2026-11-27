//! The title's decoration bake (`crate::draw` `BAKE_PIXEL_SHADERS`): it reads
//! its sources by index once, and what it bakes stays. Switches, all off by
//! default, that make what a bake draw reads be what title memory holds, and
//! the check of its sources (`VICTORY_BAKE_CHECK=1`, diagnostics only;
//! `crate::bake_check` for what it drew, `2` its late check, `4` and `8` by
//! stage: [`bits`]).
//! Their lines start with `bake remedy:` and `bake check:`.
//!
//! - `VICTORY_BAKE_LOOK_ALL=1`: the pass before the frame's first bake also
//!   looks at every slot uploaded whole that still has a fingerprint,
//!   whatever the frame of its next look (`BAKE_AHEAD` takes those of the
//!   next 12 frames); `2`: also at the slots whose looks are over.
//! - `VICTORY_BAKE_KEEP_LOOKS=1`: a look the pass before a bake takes ahead
//!   of a slot's frame that finds its memory unchanged leaves the slot's
//!   looks and frame as they were; otherwise it counts as the next look,
//!   and a burst of bakes spends the five looks in a few frames.
//! - `VICTORY_BAKE_SHOW_NOW=1`: before a bake draw, the slots that wait to
//!   show their texture until its upload has run (`VICTORY_SHOW_AFTER`,
//!   `VICTORY_UPLOAD_AHEAD`; meanwhile the neutral grey or the slot's earlier
//!   texture) show it now if that upload runs before the draw; `2`: also if
//!   it is in another list not submitted yet, as the pass before a bake
//!   trusts an upload in a list before.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

use crate::descriptor::host::HostHeap;
use crate::host::HostList;

mod bits;
#[cfg(feature = "diagnostics")]
mod check;
mod draws;
mod show;

use bits::check_bits;
pub(crate) use bits::check;
#[cfg(feature = "diagnostics")]
pub(crate) use bits::{dests_check, draw_check, late_check, numbered, stages_check};
pub(crate) use draws::{begin, in_bake, note_refused};

fn switch(name: &str) -> u8 {
    std::env::var(name).ok().and_then(|v| v.trim().parse().ok()).unwrap_or(0)
}

/// `VICTORY_BAKE_LOOK_ALL` (0, 1 or 2).
pub(crate) fn look_all() -> u8 {
    static ON: OnceLock<u8> = OnceLock::new();
    *ON.get_or_init(|| switch("VICTORY_BAKE_LOOK_ALL"))
}

/// `VICTORY_BAKE_KEEP_LOOKS=1`.
pub(crate) fn keep_looks() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| switch("VICTORY_BAKE_KEEP_LOOKS") == 1)
}

/// `VICTORY_BAKE_SHOW_NOW=1` or `2`.
pub(crate) fn show_now() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| matches!(switch("VICTORY_BAKE_SHOW_NOW"), 1 | 2))
}

/// Whether the fingerprints of slots whose looks are over are kept.
pub(crate) fn keep_finished() -> bool {
    look_all() >= 2 || check()
}

/// Whether the slots that wait to be shown after their upload are kept.
pub(crate) fn track_shows() -> bool {
    show_now() || check()
}

/// Whether anything here is on.
pub(crate) fn any() -> bool {
    look_all() > 0
        || keep_looks()
        || show_now()
        || check_bits() != 0
        || crate::descriptor::host::dynamic_wait::wait_ms() > 0
        || cfg!(feature = "diagnostics") && stats_on()
}

/// `VICTORY_DYNAMIC_STATS=1` (`crate::slotstat`), which counts bake draws.
fn stats_on() -> bool {
    #[cfg(feature = "diagnostics")]
    return crate::slotstat::on();
    #[cfg(not(feature = "diagnostics"))]
    false
}

/// A remedy's line, at its uses that are powers of two and every 64th.
fn remedy(uses: u64, line: impl FnOnce()) {
    if uses.is_power_of_two() || uses.is_multiple_of(64) {
        line();
    }
}

/// Bake draws bound since the start, and the frame of the last.
static BAKES: AtomicU64 = AtomicU64::new(0);
static FRAME: AtomicU64 = AtomicU64::new(u64::MAX);

/// After the pass before a bake draw recorded into `list` (`pass`: what it
/// did), before the draw: the slots waiting to be shown, and the check.
pub(crate) fn bound(list: &HostList, host: Option<&HostHeap>, pass: &'static str) {
    let n = BAKES.fetch_add(1, Relaxed) + 1;
    let frame = crate::frame::current();
    let first = FRAME.swap(frame, Relaxed) != frame;
    let Some(host) = host else { return };
    if show_now() {
        show::show(list, host);
    }
    #[cfg(feature = "diagnostics")]
    if numbered() {
        check::DRAW.set(n);
    }
    #[cfg(feature = "diagnostics")]
    if check() {
        check::sources(n, frame, first, host, pass);
    }
    #[cfg(feature = "diagnostics")]
    if late_check() {
        crate::bake_check::late::bake(list);
    }
    let _ = (n, first, pass);
}

/// Since the start ([`widen`]): uses, slots added, finished slots looked
/// at, of them found changed, and the microseconds.
static WIDENED: [AtomicU64; 5] = [const { AtomicU64::new(0) }; 5];

/// The pass before a bake (`again`: not the frame's first) takes `due`;
/// with [`look_all`] the frame's first takes every fingerprinted slot too.
pub(crate) fn widen(host: &HostHeap, frame: u64, again: bool, due: &mut Vec<(u32, u64)>) {
    let all = look_all();
    if all == 0 || again {
        return;
    }
    let began = std::time::Instant::now();
    let mut taken = host.texture_slots_fingerprinted();
    let (looked, changed) = if all >= 2 { host.texture_slots_relook(frame) } else { (0, Vec::new()) };
    let found = changed.len() as u64;
    taken.extend(changed);
    let known: std::collections::HashSet<u32> = due.iter().map(|d| d.0).collect();
    let before = due.len();
    due.extend(taken.into_iter().filter(|d| !known.contains(&d.0)));
    let added = (due.len() - before) as u64;
    let us = began.elapsed().as_micros() as u64;
    let uses = WIDENED[0].fetch_add(1, Relaxed) + 1;
    for (sum, n) in WIDENED[1..].iter().zip([added, looked, found, us]) {
        sum.fetch_add(n, Relaxed);
    }
    remedy(uses, || {
        let [_, added, looked, found, us] = WIDENED.each_ref().map(|c| c.load(Relaxed));
        tracing::info!(
            "bake remedy: look_all uses={uses} slots_added={added} finished_looked={looked} finished_changed={found} ms={:.1} (since the start, the pass's own looks not counted; VICTORY_BAKE_LOOK_ALL={all})",
            us as f64 / 1e3
        );
    });
}

/// Looks ahead of their frame that found the memory unchanged and kept the
/// slot's looks ([`keep_looks`]), since the start.
static KEPT: AtomicU64 = AtomicU64::new(0);

/// Whether a look of slot `index` at `frame` that found it unchanged
/// leaves the slot as it was ([`keep_looks`]).
pub(crate) fn keeps_look(host: &HostHeap, index: u32, frame: u64) -> bool {
    if !keep_looks() || host.texture_slot_due(index).is_none_or(|due| due <= frame) {
        return false;
    }
    let kept = KEPT.fetch_add(1, Relaxed) + 1;
    remedy(kept, || tracing::info!("bake remedy: keep_looks kept={kept} (since the start; VICTORY_BAKE_KEEP_LOOKS=1)"));
    true
}

#[cfg(feature = "diagnostics")]
pub(crate) use check::{counted, drawn};
