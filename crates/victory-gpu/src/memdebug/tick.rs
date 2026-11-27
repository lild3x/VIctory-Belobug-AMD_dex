//! The lines every 5 s (`crate::memdebug`): `tick`, the card's memory as
//! the system counts it beside the bytes of ours on it by kind, and the
//! process's memory; `counts`, the counters since the start. Before the
//! first, `switches`: the switches that decide them.

use std::sync::atomic::{AtomicU64, Ordering};

use super::{BUFFERS_CAPPED, TILED, WINDOWS, line, on};

/// When the last lines were written, in ms since the start (0: none yet).
static LAST: AtomicU64 = AtomicU64::new(0);

/// Whether lines are due at `now` after some at `last` (ms; 0: none yet).
fn due(last: u64, now: u64) -> bool {
    last == 0 || now >= last + 5000
}

/// What the card holds that no kind here accounts for: its use less the
/// kinds' bytes (0 if they add up to more).
fn other(used: u64, parts: &[u64]) -> u64 {
    used.saturating_sub(parts.iter().sum())
}

fn get(a: &AtomicU64) -> u64 {
    a.load(Ordering::Relaxed)
}

/// The `tick` line: the card's memory beside our bytes on it by kind, in
/// MB (texture blocks hold copies of filled textures and their free part;
/// tiles are given to copies made level by level).
fn balance(memory: [u64; 4], fps: f64, ms: f64, draws: f64) {
    let [budget, used, pc_budget, pc_used] = memory;
    let filled = get(&crate::resource::KINDS[1]);
    let targets = get(&crate::resource::HOST_TEXTURES[1]).saturating_sub(filled);
    let blocks_free = crate::pool::texture_room();
    let tiles = crate::tiles::given_total();
    let tile_heaps_free = get(&crate::tiles::STATS[3]).saturating_sub(tiles);
    let [buffers, before, windows] = crate::shadow::card_parts();
    let parts = [
        filled,
        targets,
        blocks_free,
        tiles,
        tile_heaps_free,
        buffers + before,
        windows,
    ];
    let mb = |b: u64| b >> 20;
    line(
        "tick",
        format_args!(
            "frame={} fps={fps:.1} ms={ms:.1} draws={draws:.0} budget_mb={} used_mb={} pc_budget_mb={} pc_used_mb={} \
             filled_mb={} targets_mb={} blocks_mb={} blocks_free_mb={} tiles_mb={} tile_heaps_free_mb={} \
             buffers_mb={} windows_mb={} other_mb={} {}",
            crate::frame::current(),
            mb(budget),
            mb(used),
            mb(pc_budget),
            mb(pc_used),
            mb(filled),
            mb(targets),
            mb(crate::pool::texture_blocks_bytes()),
            mb(blocks_free),
            mb(tiles),
            mb(tile_heaps_free),
            mb(buffers + before),
            mb(windows),
            mb(other(used, &parts)),
            super::process::fields()
        ),
    );
}

/// The `counts` line: what was made, failed or turned down since the start.
fn counts() {
    let mb = |b: u64| b >> 20;
    let [made, loaded] = crate::pipeline::library_counts();
    let fails: u64 = super::count::FAILS.iter().map(get).sum();
    let t = TILED.each_ref().map(get);
    let w = WINDOWS.each_ref().map(get);
    let [held, held_bytes, held_grown, held_whole] = crate::resource::HELD.each_ref().map(get);
    let [refused, refused_bytes] = crate::shadow::card_refused();
    line(
        "counts",
        format_args!(
            "fails={fails} refused_room={} tiled_whole={} tiled_no_reserved={} tiled_no_cut={} tiled_made={} \
             tiled_full_mb={} held={held} held_mb={} held_whole_mb={} held_grown={held_grown} windows_taken={} \
             windows_taken_mb={} windows_card_full={} windows_most={} windows_no_buffer={} buffers_refused={refused} \
             buffers_refused_mb={} buffers_capped={} buffers_capped_mb={} pipelines_made={made} pipelines_loaded={loaded}",
            get(&crate::draw::HEAP_TEXTURES_FULL),
            t[0],
            t[1],
            t[2],
            t[3],
            mb(get(&crate::tiles::STATS[1])),
            mb(held_bytes),
            mb(held_whole),
            w[0],
            mb(w[1]),
            w[2],
            w[4],
            w[6],
            mb(refused_bytes),
            get(&BUFFERS_CAPPED[0]),
            mb(get(&BUFFERS_CAPPED[1]))
        ),
    );
}

/// Once a second from the frame count, with that second's frame rate,
/// ms a frame and draws a frame: the lines every 5 s.
pub(crate) fn tick(host: &crate::host::Host, fps: f64, ms: f64, draws: f64) {
    if !on() {
        return;
    }
    let now = super::since_start_ms();
    let last = LAST.load(Ordering::Relaxed);
    if !due(last, now)
        || LAST
            .compare_exchange(last, now.max(1), Ordering::Relaxed, Ordering::Relaxed)
            .is_err()
    {
        return;
    }
    let memory = host.video_memory().unwrap_or_default();
    if last == 0 {
        super::switches::switches(memory[0]);
    }
    balance(memory, fps, ms, draws);
    counts();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_every_five_seconds() {
        assert!(due(0, 10));
        assert!(!due(1000, 5999));
        assert!(due(1000, 6000));
    }

    #[test]
    fn the_rest_of_the_card_is_what_no_kind_holds() {
        assert_eq!(other(10 << 30, &[3 << 30, 2 << 30, 1 << 30]), 4 << 30);
        assert_eq!(other(1 << 30, &[3 << 30]), 0);
    }
}
