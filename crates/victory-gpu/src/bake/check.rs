//! The check of a bake draw's sources ([`super::check`]): one line per bake
//! draw, before it is recorded.

use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

use crate::descriptor::host::HostHeap;

thread_local! {
    /// The number of the bake draw being prepared on this thread (0: none),
    /// for its read-back ([`super::drawn`]).
    pub(super) static DRAW: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// What the frame's first bake found: slots looked at, stale in the queue,
/// stale finished, not looked at for lack of time.
static FRAME_LOOK: [AtomicU64; 4] = [const { AtomicU64::new(0) }; 4];

/// Since the start: bake draws with something wrong in their sources (a
/// stale slot that frame, a slot waiting to be shown, an upload ahead on
/// its way, a pass cut short), stale slots found at frames' first bakes,
/// bakes with slots waiting to be shown, bakes whose pass was cut.
static SO_FAR: [AtomicU64; 4] = [const { AtomicU64::new(0) }; 4];

/// The milliseconds a frame's first bake may spend looking for stale slots
/// (`VICTORY_BAKE_CHECK_MS`, 100).
fn budget() -> std::time::Duration {
    static MS: std::sync::OnceLock<u64> = std::sync::OnceLock::new();
    let ms = *MS.get_or_init(|| {
        std::env::var("VICTORY_BAKE_CHECK_MS")
            .ok()
            .and_then(|v| v.trim().parse().ok())
            .unwrap_or(100)
    });
    std::time::Duration::from_millis(ms)
}

/// The line of bake draw `n` in `frame` (`first`: the frame's first), after
/// its pass (`pass`) and the remedies.
pub(super) fn sources(n: u64, frame: u64, first: bool, host: &HostHeap, pass: &'static str) {
    let began = std::time::Instant::now();
    if first {
        let look = host.texture_slots_stale(budget());
        for (c, v) in FRAME_LOOK.iter().zip(look) {
            c.store(v, Relaxed);
        }
        SO_FAR[1].fetch_add(look[1] + look[2], Relaxed);
    }
    let [looked, stale_queued, stale_finished, unlooked] =
        FRAME_LOOK.each_ref().map(|c| c.load(Relaxed));
    let waiting = host.shows_waiting() as u64;
    let ahead = crate::texture::ahead::on_their_way() as u64;
    let cut = pass == "cut";
    let risky = stale_queued + stale_finished + waiting + ahead > 0 || cut;
    SO_FAR[0].fetch_add(u64::from(risky), Relaxed);
    SO_FAR[2].fetch_add(u64::from(waiting > 0), Relaxed);
    SO_FAR[3].fetch_add(u64::from(cut), Relaxed);
    let [risky_so_far, stale_so_far, waiting_so_far, cut_so_far] =
        SO_FAR.each_ref().map(|c| c.load(Relaxed));
    tracing::info!(
        "bake check: sources bake={n} frame={frame} first={} pass={pass} looked={looked} stale_queued={stale_queued} stale_finished={stale_finished} unlooked={unlooked} waiting_show={waiting} ahead_on_way={ahead} risky={} ms={:.1} risky_so_far={risky_so_far} stale_so_far={stale_so_far} waiting_so_far={waiting_so_far} cut_so_far={cut_so_far}",
        u8::from(first),
        u8::from(risky),
        began.elapsed().as_secs_f64() * 1e3,
    );
}

/// Bake draws dropped since the start, and of them for lack of dynamic
/// slots.
static DROPPED: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];

/// Bake draw `bake` was not recorded; `refused` of its tables found no
/// dynamic slot.
pub(super) fn dropped(bake: u64, refused: u32) {
    let all = DROPPED[0].fetch_add(1, Relaxed) + 1;
    let slots = DROPPED[1].fetch_add(u64::from(refused > 0), Relaxed) + u64::from(refused > 0);
    let reason = if refused > 0 { "dynamic_slots" } else { "other" };
    tracing::warn!(
        "bake check: dropped bake={bake} frame={} reason={reason} tables_refused={refused} dropped_so_far={all} dropped_for_slots_so_far={slots}",
        crate::frame::current()
    );
}

/// After a draw (`ran`: it was recorded; `how`: how, and its bake program)
/// into the views at `handles`: if it was a bake draw the check reads back
/// what it drew, or says it was dropped. Returns the bake's number (0:
/// none, or dropped).
pub(crate) fn drawn(
    list: &crate::host::HostList,
    ran: bool,
    how: crate::bake_check::How,
    handles: &[u64],
    viewport: Option<&windows::Win32::Graphics::Direct3D12::D3D12_VIEWPORT>,
    scissor: Option<&windows::Win32::Foundation::RECT>,
) -> u64 {
    let bake = DRAW.take();
    if bake != 0 && ran {
        crate::bake_check::after_draw(list, bake, how, handles, viewport, scissor);
        return bake;
    }
    if bake != 0 {
        dropped(bake, super::draws::refused());
    }
    0
}

/// After a draw (`ran`: it was recorded), with the light check alone: the
/// bake's number if it was a bake draw (0: none, or dropped), read back
/// nowhere.
pub(crate) fn counted(ran: bool) -> u64 {
    let bake = DRAW.take();
    if ran { bake } else { 0 }
}
