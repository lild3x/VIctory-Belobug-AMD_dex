//! A measure of a level of block-compressed texels as they lie in a read
//! back ([`super::stages`]): of BC1, BC2 and BC3 blocks the two ends of
//! their colour part; of every kind the bytes' fingerprint and the blocks
//! that are all zeros (a level without memory reads zeros).

/// How far apart two colours are (any channel, of 255) to count as far.
const FAR: i32 = 64;
/// Bands of rows of blocks with a fingerprint of their own: of a 128x128
/// BC3 level, 8 rows of blocks, 4 KiB, a page of memory each.
pub(super) const BANDS: usize = 4;
const FNV: u64 = 0xcbf2_9ce4_8422_2325;

/// The blocks of a level: fingerprint of their bytes, and per mille of
/// blocks all zeros, whose two colour ends lie far apart, whose colour (the
/// ends' middle) lies far from the block's right or lower neighbour's, and
/// both (blocks of noise). Without colour ends (BC4 to BC7) the last three
/// are `None`. And the fingerprint of each band of rows ([`BANDS`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Blocks {
    pub(super) print: u64,
    pub(super) bands: [u64; BANDS],
    pub(super) zero: u32,
    pub(super) colour: Option<[u32; 3]>,
}

/// The bytes of a block of `format`, and where its colour ends are.
pub(super) fn layout(format: u32) -> Option<(usize, Option<usize>)> {
    match format {
        70..=72 => Some((8, Some(0))),
        73..=78 => Some((16, Some(8))),
        79..=81 => Some((8, None)),
        82..=84 | 94..=99 => Some((16, None)),
        _ => None,
    }
}

/// An RGB 5:6:5 colour of two bytes, in 8-bit channels.
fn rgb565(lo: u8, hi: u8) -> [i32; 3] {
    let c = i32::from(u16::from_le_bytes([lo, hi]));
    [
        ((c >> 11) & 31) * 255 / 31,
        ((c >> 5) & 63) * 255 / 63,
        (c & 31) * 255 / 31,
    ]
}

fn far(a: [i32; 3], b: [i32; 3]) -> bool {
    (0..3).any(|i| (a[i] - b[i]).abs() > FAR)
}

/// The ends' middle of a colour part at `at` of `block`.
fn middle(block: &[u8], at: usize) -> [i32; 3] {
    let (a, b) = (
        rgb565(block[at], block[at + 1]),
        rgb565(block[at + 2], block[at + 3]),
    );
    [0, 1, 2].map(|i| (a[i] + b[i]) / 2)
}

/// `w` x `h` blocks of `format`, rows `pitch` bytes apart in `bytes`.
pub(super) fn measure(
    format: u32,
    [w, h]: [usize; 2],
    pitch: usize,
    bytes: &[u8],
) -> Option<Blocks> {
    let (size, colour) = layout(format)?;
    let rows: Vec<&[u8]> = bytes
        .chunks(pitch)
        .take(h)
        .filter(|r| r.len() >= w * size)
        .collect();
    if rows.len() < h || w == 0 {
        return None;
    }
    let block = |x: usize, y: usize| &rows[y][x * size..(x + 1) * size];
    let mut counts = [0u64; 4];
    for (x, y) in (0..h).flat_map(|y| (0..w).map(move |x| (x, y))) {
        let b = block(x, y);
        counts[0] += u64::from(b.iter().all(|&v| v == 0));
        let Some(at) = colour else { continue };
        let ends = far(rgb565(b[at], b[at + 1]), rgb565(b[at + 2], b[at + 3]));
        let mut next = [(x + 1, y), (x, y + 1)]
            .into_iter()
            .filter(|&(nx, ny)| nx < w && ny < h);
        let apart = next.any(|(nx, ny)| far(middle(b, at), middle(block(nx, ny), at)));
        for (count, on) in counts[1..].iter_mut().zip([ends, apart, ends && apart]) {
            *count += u64::from(on);
        }
    }
    let per_mille = |n: u64| (n * 1000 / (w * h) as u64) as u32;
    let (print, bands) = prints(&rows, w * size);
    let colour = colour.map(|_| {
        [
            per_mille(counts[1]),
            per_mille(counts[2]),
            per_mille(counts[3]),
        ]
    });
    Some(Blocks {
        print,
        bands,
        zero: per_mille(counts[0]),
        colour,
    })
}

/// The fingerprint of the first `len` bytes of each of `rows`, and of each
/// band of them.
fn prints(rows: &[&[u8]], len: usize) -> (u64, [u64; BANDS]) {
    let fnv = |h: u64, b: u8| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3);
    let (mut print, mut bands) = (FNV, [FNV; BANDS]);
    for (y, row) in rows.iter().enumerate() {
        let band = &mut bands[y * BANDS / rows.len()];
        for &byte in &row[..len] {
            (print, *band) = (fnv(print, byte), fnv(*band, byte));
        }
    }
    (print, bands)
}

#[cfg(test)]
#[path = "bc_tests.rs"]
mod tests;
