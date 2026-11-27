use super::*;

const BC3: u32 = 78;

/// A BC3 block whose colour ends are `a` and `b` (RGB 5:6:5).
fn block(a: u16, b: u16) -> [u8; 16] {
    let mut out = [0x11; 16];
    out[8..10].copy_from_slice(&a.to_le_bytes());
    out[10..12].copy_from_slice(&b.to_le_bytes());
    out
}

/// Rows of `blocks` (`w` a row), each row padded to `pitch` bytes.
fn rows(blocks: &[[u8; 16]], w: usize, pitch: usize) -> Vec<u8> {
    let mut out = Vec::new();
    for row in blocks.chunks(w) {
        let start = out.len();
        row.iter().for_each(|b| out.extend_from_slice(b));
        out.resize(start + pitch, 0xee);
    }
    out
}

/// A level of zeros is all zero blocks, none of them far apart.
#[test]
fn zeros_are_zero_blocks_and_quiet() {
    let m = measure(BC3, [2, 2], 64, &[0; 128]);
    assert_eq!(m.map(|m| (m.zero, m.colour)), Some((1000, Some([0, 0, 0]))));
}

/// Blocks of one colour, and blocks whose ends are white and black alike,
/// have no neighbour far from them; the second have their ends far apart.
#[test]
fn even_blocks_are_quiet_and_ends_apart_are_counted() {
    let red = rows(&[block(0xf800, 0xf800); 4], 2, 64);
    assert_eq!(
        measure(BC3, [2, 2], 64, &red).and_then(|m| m.colour),
        Some([0, 0, 0])
    );
    let wide = rows(&[block(0xffff, 0); 4], 2, 64);
    assert_eq!(
        measure(BC3, [2, 2], 64, &wide).and_then(|m| m.colour),
        Some([1000, 0, 0])
    );
}

/// White and black blocks side by side: each with a neighbour has one far
/// from it (the last block has none).
#[test]
fn blocks_unlike_their_neighbours_are_counted() {
    let (w, k) = (block(0xffff, 0xffff), block(0, 0));
    let checks = rows(&[w, k, k, w], 2, 64);
    assert_eq!(
        measure(BC3, [2, 2], 64, &checks).and_then(|m| m.colour),
        Some([0, 750, 0])
    );
}

/// The fingerprint is of the blocks alone, not of the rows' padding; a
/// format without colour ends gets none of their counts.
#[test]
fn the_print_skips_padding_and_bc7_has_no_colour_counts() {
    let a = rows(&[block(1, 2); 4], 2, 64);
    let b = rows(&[block(1, 2); 4], 2, 256);
    let (ma, mb) = (measure(BC3, [2, 2], 64, &a), measure(BC3, [2, 2], 256, &b));
    assert_eq!(ma.map(|m| m.print), mb.map(|m| m.print));
    assert_eq!(measure(98, [2, 2], 64, &a).map(|m| m.colour), Some(None));
    assert_eq!(measure(28, [2, 2], 64, &a), None);
}

/// A block changed in the third row of four changes the print and the
/// third band's alone.
#[test]
fn a_changed_row_changes_its_band_alone() {
    let mut blocks = [block(1, 2); 8];
    let before = measure(BC3, [2, 4], 64, &rows(&blocks, 2, 64));
    blocks[5] = block(3, 4);
    let after = measure(BC3, [2, 4], 64, &rows(&blocks, 2, 64));
    let (Some(a), Some(b)) = (before, after) else {
        panic!("both measured");
    };
    assert_ne!(a.print, b.print);
    let differ: Vec<bool> = (0..BANDS).map(|i| a.bands[i] != b.bands[i]).collect();
    assert_eq!(differ, [false, false, true, false]);
}
