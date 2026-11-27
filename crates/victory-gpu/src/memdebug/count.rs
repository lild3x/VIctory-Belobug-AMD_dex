//! Counters of what failed or was turned down, with a line for the first
//! of each kind (`crate::memdebug`).

use std::sync::atomic::{AtomicU64, Ordering};

use super::{line, on};

/// Places that make the host's resources and heaps ([`failed`]).
#[derive(Clone, Copy)]
pub(crate) enum Site {
    HostTexture,
    ReservedTexture,
    TextureBlock,
    TextureInBlock,
    TileHeap,
    UploadBuffer,
    ReadBackBuffer,
    SharedBuffer,
    MappedCardBuffer,
    CardBuffer,
    Twin,
}

const SITES: [&str; 11] = [
    "host_texture",
    "reserved_texture",
    "texture_block",
    "texture_in_block",
    "tile_heap",
    "upload_buffer",
    "read_back_buffer",
    "shared_buffer",
    "mapped_card_buffer",
    "card_buffer",
    "twin",
];

/// Creations that failed since the start, by [`Site`].
pub(crate) static FAILS: [AtomicU64; 11] = [const { AtomicU64::new(0) }; 11];

/// Whether the `n`th event of a kind gets a line of its own: the first 16,
/// then every power of two.
fn said_alone(n: u64) -> bool {
    n <= 16 || n.is_power_of_two()
}

/// A creation at `site` of `bytes` failed with `error`: counted, and said.
pub(crate) fn failed(site: Site, error: &windows::core::Error, bytes: u64) {
    let n = FAILS[site as usize].fetch_add(1, Ordering::Relaxed) + 1;
    if on() && said_alone(n) {
        let hr = error.code().0 as u32;
        line(
            "fail",
            format_args!(
                "site={} hr={hr:#010x} bytes={bytes} n={n}",
                SITES[site as usize]
            ),
        );
    }
}

/// Since the start, of host copies that could be made level by level
/// (`crate::tiles`): made whole as their levels are all there; no reserved
/// texture; reserved but not cut into tiles; made level by level.
pub(crate) static TILED: [AtomicU64; 4] = [const { AtomicU64::new(0) }; 4];

const TILED_KINDS: [&str; 4] = ["whole", "no_reserved", "no_cut", "made"];

/// A host copy that could be made level by level went `kind`
/// ([`TILED`]), for a texture of `format`, `width`x`height`, `levels`.
pub(crate) fn tiled(kind: usize, format: u32, width: u64, height: u32, levels: u16, bytes: u64) {
    let n = TILED[kind].fetch_add(1, Ordering::Relaxed) + 1;
    if on() && said_alone(n) {
        line(
            "tiled",
            format_args!(
                "outcome={} format={format} w={width} h={height} levels={levels} bytes={bytes} n={n}",
                TILED_KINDS[kind]
            ),
        );
    }
}

/// Reserved host copies the card would not cut into tiles, since the start.
pub(crate) static CUT_FAILS: AtomicU64 = AtomicU64::new(0);

/// A reserved host copy was not cut into tiles (`crate::tiles::cut`), `why`.
pub(crate) fn cut_failed(why: &str) {
    let n = CUT_FAILS.fetch_add(1, Ordering::Relaxed) + 1;
    if on() && said_alone(n) {
        line("cut", format_args!("why={why} n={n}"));
    }
}

/// Since the start, windows outside buffers asked for a side on the card
/// (`crate::shadow`): taken, and their bytes; turned down as the card is
/// past eight tenths of its budget, and their bytes; past the most bytes;
/// for want of a buffer.
pub(crate) static WINDOWS: [AtomicU64; 7] = [const { AtomicU64::new(0) }; 7];

const WINDOW_KINDS: [&str; 4] = ["taken", "card_full", "most", "no_buffer"];

/// A window of `size` bytes went `kind` ([`WINDOWS`]); `used` and
/// `budget`: the card's, in bytes.
pub(crate) fn window(kind: usize, size: u64, used: u64, budget: u64) {
    let n = WINDOWS[kind * 2].fetch_add(1, Ordering::Relaxed) + 1;
    if kind < 3 {
        WINDOWS[kind * 2 + 1].fetch_add(size, Ordering::Relaxed);
    }
    if on() && said_alone(n) {
        let mb = |b: u64| b >> 20;
        line(
            "window",
            format_args!(
                "outcome={} kb={} used_mb={} budget_mb={} n={n}",
                WINDOW_KINDS[kind],
                size >> 10,
                mb(used),
                mb(budget)
            ),
        );
    }
}

/// Title buffers whose card copy was turned down as the copies' most
/// bytes were reached (`crate::shadow`), and their bytes.
pub(crate) static BUFFERS_CAPPED: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];

/// A card copy of `size` bytes was turned down at the most, `most`.
pub(crate) fn buffer_capped(size: u64, most: u64) {
    let n = BUFFERS_CAPPED[0].fetch_add(1, Ordering::Relaxed) + 1;
    BUFFERS_CAPPED[1].fetch_add(size, Ordering::Relaxed);
    if on() && said_alone(n) {
        line(
            "buffer",
            format_args!(
                "outcome=most kb={} most_mb={} n={n}",
                size >> 10,
                most >> 20
            ),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_alone_thin_out() {
        let alone: Vec<u64> = (1..=70).filter(|&n| said_alone(n)).collect();
        assert_eq!(
            alone,
            [
                1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 32, 64
            ]
        );
    }
}
