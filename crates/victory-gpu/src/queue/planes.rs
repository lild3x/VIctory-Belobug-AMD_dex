//! The planes a present names (`D3D12XBOX_PRESENT_PLANE_PARAMETERS`), read
//! from their bytes, and where each lands in our window. The console lays
//! them one over the other itself; our window has the first plane's size.

/// Bytes of a plane's description on x64: token @0, resource count @8,
/// resources @0x10, source rectangles @0x18, placement @0x20 (four floats),
/// colour space @0x28, scale filter @0x2c, extended count @0x30, extended
/// descriptions @0x38, flags @0x40 (the GDK's layout, as public mirrors of
/// it give it).
pub(crate) const STRIDE: usize = 0x48;

/// A plane's description as the title wrote it (pointers as addresses).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct Desc {
    pub(crate) token: u64,
    pub(crate) count: u32,
    pub(crate) resources: u64,
    pub(crate) sources: u64,
    pub(crate) placement: u64,
    pub(crate) color_space: u32,
    pub(crate) filter: u32,
    pub(crate) extended_count: u32,
    pub(crate) extended: u64,
    pub(crate) flags: u32,
}

fn word(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?))
}

fn quad(b: &[u8], at: usize) -> Option<u64> {
    Some(u64::from_le_bytes(b.get(at..at + 8)?.try_into().ok()?))
}

impl Desc {
    /// The description in `b` (at least [`STRIDE`] bytes).
    pub(crate) fn parse(b: &[u8]) -> Option<Desc> {
        (b.len() >= STRIDE).then_some(())?;
        Some(Desc {
            token: quad(b, 0)?,
            count: word(b, 8)?,
            resources: quad(b, 0x10)?,
            sources: quad(b, 0x18)?,
            placement: quad(b, 0x20)?,
            color_space: word(b, 0x28)?,
            filter: word(b, 0x2c)?,
            extended_count: word(b, 0x30)?,
            extended: quad(b, 0x38)?,
            flags: word(b, 0x40)?,
        })
    }
}

/// A `D3D12_RECT` (left, top, right, bottom) from its 16 bytes.
pub(crate) fn rect(b: &[u8]) -> Option<[i32; 4]> {
    let w = |i: usize| word(b, 4 * i).map(|v| v as i32);
    Some([w(0)?, w(1)?, w(2)?, w(3)?])
}

/// A `D3D12XBOX_VIEW_RECT` (four floats) from its 16 bytes.
pub(crate) fn view_rect(b: &[u8]) -> Option<[f32; 4]> {
    let w = |i: usize| word(b, 4 * i).map(f32::from_bits);
    Some([w(0)?, w(1)?, w(2)?, w(3)?])
}

/// The part (left, top, right, bottom) of a `width` x `height` texture a
/// plane shows: its source rectangle if that is a part of the texture with
/// something in it, else all of it.
pub(crate) fn source(rect: Option<[i32; 4]>, width: u32, height: u32) -> [u32; 4] {
    let all = [0, 0, width, height];
    let Some([l, t, r, b]) = rect else { return all };
    let inside = 0 <= l && l < r && 0 <= t && t < b && r as u32 <= width && b as u32 <= height;
    if inside { [l as u32, t as u32, r as u32, b as u32] } else { all }
}

/// Where a plane lands in a `width` x `height` window, as a viewport (x, y,
/// width, height): its placement, in fractions of the window, if that is a
/// part of it with something in it, else the whole window.
pub(crate) fn placement(rect: Option<[f32; 4]>, width: u32, height: u32) -> [f32; 4] {
    let (w, h) = (width as f32, height as f32);
    let all = [0.0, 0.0, w, h];
    let Some([l, t, r, b]) = rect else { return all };
    let part = |lo: f32, hi: f32| (0.0..=1.0).contains(&lo) && (0.0..=1.0).contains(&hi) && lo < hi;
    if part(l, r) && part(t, b) { [l * w, t * h, (r - l) * w, (b - t) * h] } else { all }
}

/// What the shader adds to and multiplies its 0..1 corner by to sample
/// `source` of a `width` x `height` texture: (u, v, du, dv).
pub(crate) fn sampled(source: [u32; 4], width: u32, height: u32) -> [f32; 4] {
    let (w, h) = (width.max(1) as f32, height.max(1) as f32);
    let [l, t, r, b] = source.map(|v| v as f32);
    [l / w, t / h, (r - l) / w, (b - t) / h]
}

/// How a plane's colour goes over what lies under it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Alpha {
    /// Colour already multiplied by its alpha (what the title's interface
    /// draws leave in a target cleared to nothing: colour by source alpha,
    /// alpha by one, both over one minus source alpha).
    Premultiplied,
    /// Colour to be multiplied by its alpha.
    Straight,
}

impl Alpha {
    /// The fusion `VICTORY_PLANE_ALPHA` names (`straight`; else premultiplied).
    pub(crate) fn of(value: Option<&str>) -> Alpha {
        match value.map(str::trim) {
            Some("straight") => Alpha::Straight,
            _ => Alpha::Premultiplied,
        }
    }
}

/// The planes drawn, in order, over the first plane's copy (`over_base`)
/// or over black: those after the first in the array's order, or with
/// `VICTORY_PLANE_ORDER=reversed` all of them from the last.
pub(crate) fn order(planes: usize, value: Option<&str>) -> (bool, Vec<usize>) {
    if value.map(str::trim) == Some("reversed") {
        (false, (0..planes).rev().collect())
    } else {
        (true, (1..planes).collect())
    }
}

/// The format a texture of `format` is sampled through, and whether that
/// is sRGB (its samples are encoded again, as the screen shows the bits):
/// typeless colour formats as their UNORM or float one; `None`: another
/// typeless one.
pub(crate) fn view_format(format: u32) -> Option<(u32, bool)> {
    const AS: [(u32, u32); 4] = [(27, 28), (90, 87), (23, 24), (9, 10)];
    const TYPELESS: [u32; 21] = [1, 5, 9, 15, 19, 23, 27, 33, 39, 44, 48, 53, 59, 72, 75, 78, 82, 90, 92, 94, 97];
    if let Some(&(_, typed)) = AS.iter().find(|&&(f, _)| f == format) {
        return Some((typed, false));
    }
    if format == 0 || TYPELESS.contains(&format) {
        return None;
    }
    Some((format, matches!(format, 29 | 91 | 93)))
}

/// `bytes` in hexadecimal, a space between groups of eight.
#[cfg(any(test, feature = "diagnostics"))]
pub(crate) fn hex(bytes: &[u8]) -> String {
    let groups: Vec<String> = bytes.chunks(8).map(|g| g.iter().map(|b| format!("{b:02x}")).collect()).collect();
    groups.join(" ")
}

#[cfg(test)]
#[path = "planes_tests.rs"]
mod tests;
