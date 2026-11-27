//! The picture of a bake's rectangle the check found rough ([`super`]).

use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

use super::{Back, measure};

/// The colours of `w` x `h` pixels of `format`, `bpp` bytes each, rows
/// `pitch` bytes apart in `bytes`, as 8-bit RGB.
pub(super) fn rgb_of(
    format: u32,
    bpp: usize,
    [w, h]: [usize; 2],
    pitch: usize,
    bytes: &[u8],
) -> Vec<u8> {
    let mut rgb = Vec::with_capacity(w * h * 3);
    for row in bytes.chunks(pitch).take(h) {
        for px in row.chunks_exact(bpp).take(w) {
            let ([r, g, b, _], _) = measure::decode(format, px);
            rgb.extend([r, g, b]);
        }
    }
    rgb
}

/// A rough rectangle (`back`, its rows in `bytes`) saved as
/// `bake-<n>-f<frame>-t<target>.png` in the capture folder
/// (`VICTORY_CAPTURE`), the first 64 of a run.
pub(super) fn save_rough(back: &Back, bytes: &[u8]) {
    static SAVED: AtomicU64 = AtomicU64::new(0);
    let Some(folder) = crate::capture::folder() else {
        return;
    };
    if SAVED.fetch_add(1, Relaxed) >= 64 {
        return;
    }
    let [_, _, w, h] = back.rect;
    let rgb = rgb_of(
        back.format,
        back.bpp as usize,
        [w as usize, h as usize],
        back.pitch as usize,
        bytes,
    );
    let path = folder.join(format!(
        "bake-{}-f{}-t{}.png",
        back.shot.bake, back.frame, back.shot.target
    ));
    if let Err(e) = std::fs::write(&path, crate::capture::png(w, h, &rgb)) {
        tracing::warn!(error = %e, path = %path.display(), "bake check: rough bake not saved");
    }
}
