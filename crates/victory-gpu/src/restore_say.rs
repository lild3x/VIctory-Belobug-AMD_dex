//! The restore's counts and lines ([`super`]): a line for each event, the
//! first 200 of a kind and then one in 1000, and the counts every 30 s.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

use windows::Win32::Graphics::Direct3D12::ID3D12Resource;

/// Since the start: copies that found an upload of their texture waiting
/// in another list (textures armed), keeps made, keeps refused, snapshots
/// recorded; uploads that reached the queue behind a copy into the same
/// host copy, of them put back whole, and left as they ran; uploads behind
/// a copy into another host copy; lists that copied back.
pub(super) static COUNTS: [AtomicU64; 9] = [const { AtomicU64::new(0) }; 9];
pub(super) const ARMED: usize = 0;
pub(super) const KEEPS: usize = 1;
pub(super) const REFUSED: usize = 2;
pub(super) const SNAPSHOTS: usize = 3;
const LATE: usize = 4;
const RESTORED: usize = 5;
const LEFT: usize = 6;
const OTHER: usize = 7;
pub(super) const LISTS: usize = 8;

/// Adds one to count `n`: its new value.
pub(super) fn count(n: usize) -> u64 {
    COUNTS[n].fetch_add(1, Relaxed) + 1
}

fn get(n: usize) -> u64 {
    COUNTS[n].load(Relaxed)
}

/// Whether the `n`th line of a kind is written.
fn said(n: u64) -> bool {
    n <= 200 || n.is_multiple_of(1000)
}

/// What became of an upload that reached the queue behind a copy.
pub(super) enum Outcome {
    /// Copied back right behind its list; `covered`: everything the copies
    /// wrote, as last written.
    Restored { covered: bool },
    /// Not copied back, and why.
    Left(&'static str),
}

/// Texture `texture` (host copy `host`) was armed: `waiting` uploads of it
/// in other lists; `refused`: why it has no keep.
pub(super) fn armed(texture: usize, host: &ID3D12Resource, waiting: usize, refused: Option<&str>) {
    let n = count(ARMED);
    if refused.is_some() && super::restores() {
        count(REFUSED);
    }
    if !said(n) {
        return;
    }
    // SAFETY: a live texture.
    let d = unsafe { host.GetDesc() };
    tracing::info!(
        "copy restore: armed texture={texture:#x} size={}x{} levels={} format={} frame={} uploads_elsewhere={waiting} keep={} armed_so_far={n}",
        d.Width,
        d.Height,
        d.MipLevels,
        d.Format.0,
        crate::frame::current(),
        refused.unwrap_or("yes")
    );
}

/// An upload of `texture` recorded into `list` reached the queue behind a
/// copy into it.
pub(super) fn late(texture: usize, list: usize, outcome: Outcome) {
    let n = count(LATE);
    let (restored, covered, why) = match outcome {
        Outcome::Restored { covered } => (true, covered, if covered { "-" } else { "the keep is behind a copy" }),
        Outcome::Left(why) => (false, false, why),
    };
    count(if restored && covered { RESTORED } else { LEFT });
    if !said(n) {
        return;
    }
    tracing::warn!(
        "copy restore: late upload texture={texture:#x} list={list:#x} frame={} restored={restored} covered={covered} why={why} late_so_far={n} restored_so_far={} left_so_far={}",
        crate::frame::current(),
        get(RESTORED),
        get(LEFT)
    );
}

/// An upload of `texture` recorded into `list` reached the queue behind a
/// copy into another host copy of it.
pub(super) fn other_copy(texture: usize, list: usize) {
    let n = count(OTHER);
    if said(n) {
        tracing::info!(
            "copy restore: upload into another host copy texture={texture:#x} list={list:#x} frame={} other_so_far={n}",
            crate::frame::current()
        );
    }
}

/// The counts, every 30 s (asked at every list submitted).
pub(super) fn now_and_then() {
    static START: OnceLock<std::time::Instant> = OnceLock::new();
    static LAST: AtomicU64 = AtomicU64::new(0);
    let now = START.get_or_init(std::time::Instant::now).elapsed().as_secs();
    let last = LAST.load(Relaxed);
    if now < last + 30 || LAST.compare_exchange(last, now, Relaxed, Relaxed).is_err() {
        return;
    }
    tracing::info!(
        "copy restore: so far frame={} armed={} keeps={} keep_refused={} snapshots={} late={} restored={} left={} other_copy={} lists={} (VICTORY_COPY_RESTORE {:?})",
        crate::frame::current(),
        get(ARMED),
        get(KEEPS),
        get(REFUSED),
        get(SNAPSHOTS),
        get(LATE),
        get(RESTORED),
        get(LEFT),
        get(OTHER),
        get(LISTS),
        super::mode()
    );
}
