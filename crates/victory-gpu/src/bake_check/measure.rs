//! What a rectangle of a bake's target holds, from its pixels alone
//! ([`super`]): a fingerprint, and the shares of black, of see-through and
//! of rough pixels that tell a bad bake (black face, see-through head,
//! coloured specks) from a good one.

/// What a rectangle of pixels holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct Measure {
    /// FNV-1a of the rectangle's size and of each row's pixel bytes (not
    /// the row padding).
    pub(crate) print: u64,
    /// Per mille of the pixels: black (every colour channel under 4 of
    /// 255), with alpha 0 (only formats that have alpha).
    pub(crate) black: u32,
    pub(crate) clear: u32,
    /// The mean difference of brightness between a pixel and its right and
    /// lower neighbours, in tenths of a step of 255.
    pub(crate) noise: u32,
    /// Per mille of those neighbour pairs that differ by more than 48 of 255.
    pub(crate) rough: u32,
}

/// Bytes a pixel of DXGI `format` takes, for the formats of colour targets.
pub(crate) fn pixel_bytes(format: u32) -> Option<u32> {
    match format {
        1..=4 => Some(16),
        9..=18 => Some(8),
        23..=39 | 41..=43 | 87..=93 => Some(4),
        48..=54 | 56..=59 => Some(2),
        60..=65 => Some(1),
        _ => None,
    }
}

fn half(bits: u16) -> f32 {
    let (exp, mant) = (i32::from(bits >> 10 & 0x1f), f32::from(bits & 0x3ff));
    let sign = if bits & 0x8000 != 0 { -1.0 } else { 1.0 };
    match exp {
        0 => sign * mant / 1024.0 / 16384.0,
        31 => sign * f32::MAX,
        _ => sign * (1.0 + mant / 1024.0) * 2f32.powi(exp - 15),
    }
}

fn unit(v: f32) -> u8 {
    (v.clamp(0.0, 1.0) * 255.0).round() as u8
}

/// A pixel of `format` as red, green, blue, alpha (0-255), and whether the
/// format has alpha.
pub(crate) fn decode(format: u32, px: &[u8]) -> ([u8; 4], bool) {
    let word = |i: usize| u32::from_le_bytes([px[i], px[i + 1], px[i + 2], px[i + 3]]);
    match format {
        27..=32 => ([px[0], px[1], px[2], px[3]], true),
        87 | 90 | 91 => ([px[2], px[1], px[0], px[3]], true),
        88 | 92 | 93 => ([px[2], px[1], px[0], 255], false),
        23..=25 => {
            let v = word(0);
            let c = |shift: u32| ((v >> shift & 0x3ff) >> 2) as u8;
            ([c(0), c(10), c(20), ((v >> 30) * 85) as u8], true)
        }
        10 => {
            let h = |i: usize| unit(half(u16::from_le_bytes([px[2 * i], px[2 * i + 1]])));
            ([h(0), h(1), h(2), h(3)], true)
        }
        9 | 11..=14 => ([px[1], px[3], px[5], px[7]], true),
        41 => {
            let v = unit(f32::from_bits(word(0)));
            ([v, v, v, 255], false)
        }
        _ => ([px[0], px[0], px[0], 255], false),
    }
}

fn brightness([r, g, b, _]: [u8; 4]) -> i32 {
    (2 * i32::from(r) + 5 * i32::from(g) + i32::from(b)) / 8
}

/// Measures `w` x `h` pixels of `format`, `bpp` bytes each, rows `pitch`
/// bytes apart in `bytes`. `None` if `bytes` is too short.
pub(crate) fn measure(
    format: u32,
    bpp: usize,
    w: usize,
    h: usize,
    pitch: usize,
    bytes: &[u8],
) -> Option<Measure> {
    if w == 0 || h == 0 || bpp == 0 || pitch < w * bpp || bytes.len() < pitch * (h - 1) + w * bpp {
        return None;
    }
    let mut print = 0xcbf2_9ce4_8422_2325u64;
    for b in (w as u64)
        .to_le_bytes()
        .iter()
        .chain(&(h as u64).to_le_bytes())
    {
        print = (print ^ u64::from(*b)).wrapping_mul(0x100_0000_01b3);
    }
    let (mut black, mut clear, mut sum, mut rough, mut pairs) = (0u64, 0u64, 0u64, 0u64, 0u64);
    let mut above: Vec<i32> = vec![0; w];
    for y in 0..h {
        let row = &bytes[y * pitch..y * pitch + w * bpp];
        for b in row {
            print = (print ^ u64::from(*b)).wrapping_mul(0x100_0000_01b3);
        }
        let mut left = None;
        for (x, px) in row.chunks_exact(bpp).enumerate() {
            let (rgba, alpha) = decode(format, px);
            black += u64::from(rgba[..3].iter().all(|&c| c < 4));
            clear += u64::from(alpha && rgba[3] == 0);
            let l = brightness(rgba);
            let near = [left, (y > 0).then(|| above[x])];
            for d in near
                .into_iter()
                .flatten()
                .map(|n: i32| (n - l).unsigned_abs())
            {
                sum += u64::from(d);
                rough += u64::from(d > 48);
                pairs += 1;
            }
            left = Some(l);
            above[x] = l;
        }
    }
    let all = (w * h) as u64;
    let per_mille = |n: u64, of: u64| if of == 0 { 0 } else { (n * 1000 / of) as u32 };
    let noise = if pairs == 0 {
        0
    } else {
        (sum * 10 / pairs) as u32
    };
    Some(Measure {
        print,
        black: per_mille(black, all),
        clear: per_mille(clear, all),
        noise,
        rough: per_mille(rough, pairs),
    })
}

#[cfg(test)]
#[path = "measure_tests.rs"]
mod tests;
