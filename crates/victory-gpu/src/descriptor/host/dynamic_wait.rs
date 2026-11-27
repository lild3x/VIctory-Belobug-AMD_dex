//! Waiting for dynamic slots instead of dropping the draw
//! (`VICTORY_DYNAMIC_WAIT_MS`, 0: off, as before). A draw whose table finds
//! no free dynamic slot is dropped (`crate::draw` `bind`); on a host heap
//! capped at a million views (NVIDIA) that is thousands of draws a frame.
//! The slots come back when the flights that hold them land
//! (`crate::host::poke_landing`). With the switch the draw asks the thread
//! that lands them to reset what has landed, and looks again every 0.2 ms,
//! within that many milliseconds a frame in all; a draw of the title's bake
//! (`crate::bake`) may wait up to a second of its own, its result stays.

use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

use super::HostHeap;

/// `VICTORY_DYNAMIC_WAIT_MS`.
pub(crate) fn wait_ms() -> u64 {
    static MS: std::sync::OnceLock<u64> = std::sync::OnceLock::new();
    *MS.get_or_init(|| {
        std::env::var("VICTORY_DYNAMIC_WAIT_MS")
            .ok()
            .and_then(|v| v.trim().parse().ok())
            .unwrap_or(0)
    })
}

/// The frame of the microseconds spent waiting in it.
static FRAME: AtomicU64 = AtomicU64::new(u64::MAX);
static FRAME_US: AtomicU64 = AtomicU64::new(0);
/// Since the start: waits, of them that found slots, of them for bake draws,
/// refusals left after a wait or with the frame's time spent, microseconds,
/// frames with waits.
static WAITS: [AtomicU64; 6] = [const { AtomicU64::new(0) }; 6];

impl HostHeap {
    /// [`HostHeap::dynamic`] after it found no room, with the switch: the
    /// slots once flights have given enough back, if they do in time.
    pub(crate) fn dynamic_wait(&self, n: u32) -> Option<u32> {
        let ms = wait_ms();
        if ms == 0 || self.sampler || n == 0 || n > self.dynamic {
            return None;
        }
        let frame = crate::frame::current();
        if FRAME.swap(frame, Relaxed) != frame {
            FRAME_US.store(0, Relaxed);
            WAITS[5].fetch_add(1, Relaxed);
        }
        let bake = crate::bake::in_bake();
        let allowed = if bake {
            1_000_000
        } else {
            (ms * 1000).saturating_sub(FRAME_US.load(Relaxed))
        };
        if allowed == 0 {
            WAITS[3].fetch_add(1, Relaxed);
            return None;
        }
        let began = std::time::Instant::now();
        crate::host::poke_landing();
        let mut got = None;
        while got.is_none() && (began.elapsed().as_micros() as u64) < allowed {
            std::thread::sleep(std::time::Duration::from_micros(200));
            let free = self.free.load(Relaxed) >= n && n < self.too_long.load(Relaxed);
            if free {
                got = self.dynamic(n);
            }
        }
        let us = began.elapsed().as_micros() as u64;
        if !bake {
            FRAME_US.fetch_add(us, Relaxed);
        }
        let waits = WAITS[0].fetch_add(1, Relaxed) + 1;
        for (sum, v) in WAITS[1..].iter().zip([
            u64::from(got.is_some()),
            u64::from(bake),
            u64::from(got.is_none()),
            us,
        ]) {
            sum.fetch_add(v, Relaxed);
        }
        if waits.is_power_of_two() || waits.is_multiple_of(256) {
            let [_, found, bakes, refused, us, frames] = WAITS.each_ref().map(|c| c.load(Relaxed));
            tracing::info!(
                "dynamic slots: waits={waits} found={found} for_bakes={bakes} still_refused={refused} ms={:.1} ms_per_frame_with_waits={:.2} (since the start; VICTORY_DYNAMIC_WAIT_MS={ms})",
                us as f64 / 1e3,
                us as f64 / 1e3 / frames.max(1) as f64
            );
        }
        got
    }
}
