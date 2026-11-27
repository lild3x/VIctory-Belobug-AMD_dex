//! The check of what the title's decoration bake drew (`VICTORY_BAKE_CHECK=1`,
//! with the `diagnostics` feature; off): after each draw of a bake program
//! (`crate::draw` `BAKE_PIXEL_SHADERS`) the rectangle it drew into, on every
//! target bound, is copied into a read-back buffer of ours, and once the list
//! has run (`crate::host` `read_backs`) one line says what is there
//! ([`measure::Measure`]). The lines about the bake's sources are
//! `crate::bake`'s.

mod bc;
pub(crate) mod late;
mod measure;
pub(crate) mod overwrites;
mod picture;
mod record;
pub(crate) mod stages;

pub(crate) use record::{How, after_draw};

use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

use windows::Win32::Graphics::Direct3D12::*;

/// The copy to make of one target of a bake draw: the bake, how it was
/// drawn and its pixel program, the target, its level and array slice.
struct Shot {
    bake: u64,
    how: How,
    target: usize,
    level: u32,
    slice: u32,
}

/// A copy of a bake's rectangle, measured once its list has run.
pub(crate) struct Back {
    buffer: ID3D12Resource,
    frame: u64,
    rect: [u32; 4],
    format: u32,
    bpp: u32,
    pitch: u32,
    shot: Shot,
    /// A look at a destination ([`stages`]): its number and the look's.
    dest: Option<(u64, usize)>,
}

/// Since the start: rectangles measured; of them mostly black (over 900 per
/// mille), mostly see-through, rough (over 100 per mille of rough pairs).
static OUTS: [AtomicU64; 4] = [const { AtomicU64::new(0) }; 4];

/// The rectangle a draw covers: the first viewport within the first
/// scissor, within `width` x `height`; (x, y, w, h).
fn covered(
    viewport: Option<&D3D12_VIEWPORT>,
    scissor: Option<&windows::Win32::Foundation::RECT>,
    width: u64,
    height: u32,
) -> Option<[u32; 4]> {
    let v = viewport?;
    let mut r = [
        v.TopLeftX.max(0.0),
        v.TopLeftY.max(0.0),
        v.TopLeftX + v.Width,
        v.TopLeftY + v.Height,
    ]
    .map(|c| c as i64);
    if let Some(s) = scissor {
        r = [
            r[0].max(i64::from(s.left)),
            r[1].max(i64::from(s.top)),
            r[2].min(i64::from(s.right)),
            r[3].min(i64::from(s.bottom)),
        ];
    }
    r[2] = r[2].min(width as i64);
    r[3] = r[3].min(i64::from(height));
    (r[2] > r[0] && r[3] > r[1]).then(|| {
        [
            r[0] as u32,
            r[1] as u32,
            (r[2] - r[0]) as u32,
            (r[3] - r[1]) as u32,
        ]
    })
}

/// Once the list of `back` has run: its line.
pub(crate) fn land(back: &Back) {
    let [x, y, w, h] = back.rect;
    let mut data = std::ptr::null_mut();
    // SAFETY: our read-back buffer, written by the list that has run.
    if unsafe { back.buffer.Map(0, None, Some(&mut data)) }.is_err() || data.is_null() {
        return;
    }
    let len = back.pitch as usize * h as usize;
    // SAFETY: the mapped buffer holds `h` rows of `pitch` bytes.
    let bytes = unsafe { std::slice::from_raw_parts(data.cast::<u8>(), len) };
    if back.dest.is_some() {
        stages::landed(back, bytes);
        // SAFETY: mapped above.
        unsafe { back.buffer.Unmap(0, None) };
        return;
    }
    let m = measure::measure(
        back.format,
        back.bpp as usize,
        w as usize,
        h as usize,
        back.pitch as usize,
        bytes,
    );
    if m.is_some_and(|m| m.rough > 100) {
        picture::save_rough(back, bytes);
    }
    // SAFETY: mapped above.
    unsafe { back.buffer.Unmap(0, None) };
    let Some(m) = m else { return };
    if crate::bake::stages_check() {
        stages::target_landed(back.shot.bake, m.rough, m.black);
    }
    let outs = OUTS[0].fetch_add(1, Relaxed) + 1;
    let black = OUTS[1].fetch_add(u64::from(m.black > 900), Relaxed) + u64::from(m.black > 900);
    let clear = OUTS[2].fetch_add(u64::from(m.clear > 900), Relaxed) + u64::from(m.clear > 900);
    let rough = OUTS[3].fetch_add(u64::from(m.rough > 100), Relaxed) + u64::from(m.rough > 100);
    tracing::info!(
        "bake check: out bake={} frame={} draw={} pixel={} target={} level={} slice={} rect={w}x{h}+{x}+{y} format={} print={:016x} black={} clear={} noise={} rough={} outs_so_far={outs} black_so_far={black} clear_so_far={clear} rough_so_far={rough}",
        back.shot.bake,
        back.frame,
        back.shot.how.0,
        back.shot.how.1,
        back.shot.target,
        back.shot.level,
        back.shot.slice,
        back.format,
        m.print,
        m.black,
        m.clear,
        m.noise,
        m.rough,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The rectangle is the viewport cut by the scissor and the texture.
    #[test]
    fn the_rectangle_is_the_viewport_within_scissor_and_texture() {
        let v = D3D12_VIEWPORT {
            TopLeftX: 0.0,
            TopLeftY: 0.0,
            Width: 256.0,
            Height: 256.0,
            MinDepth: 0.0,
            MaxDepth: 1.0,
        };
        assert_eq!(covered(Some(&v), None, 2048, 2048), Some([0, 0, 256, 256]));
        let s = windows::Win32::Foundation::RECT {
            left: 16,
            top: 0,
            right: 128,
            bottom: 300,
        };
        assert_eq!(
            covered(Some(&v), Some(&s), 2048, 2048),
            Some([16, 0, 112, 256])
        );
        assert_eq!(covered(Some(&v), None, 100, 50), Some([0, 0, 100, 50]));
        assert_eq!(covered(None, None, 100, 50), None);
    }

    /// A view's level and slice: of a 2D view its level, of an array view
    /// its first slice too, of any other the first of both.
    #[test]
    fn a_view_names_its_level_and_slice() {
        assert_eq!(record::level_and_slice([28, 4, 3, 0, 0, 0]), (3, 0));
        assert_eq!(record::level_and_slice([28, 5, 2, 7, 1, 0]), (2, 7));
        assert_eq!(record::level_and_slice([28, 6, 9, 9, 0, 0]), (0, 0));
    }

    /// A rough rectangle's picture has its pixels' colours, row by row,
    /// without the rows' padding.
    #[test]
    fn a_rough_rectangle_is_pictured_in_its_colours() {
        let bytes = [
            1, 2, 3, 4, 5, 6, 7, 8, 0, 0, 9, 10, 11, 12, 13, 14, 15, 16, 0, 0,
        ];
        let rgb = [1, 2, 3, 5, 6, 7, 9, 10, 11, 13, 14, 15];
        assert_eq!(picture::rgb_of(28, 4, [2, 2], 10, &bytes), rgb);
    }
}
