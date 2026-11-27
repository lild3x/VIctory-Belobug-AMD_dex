//! Tests of [`super`].

use super::*;

const RGBA8: u32 = 28;

fn image(w: usize, h: usize, pitch: usize, px: impl Fn(usize, usize) -> [u8; 4]) -> Vec<u8> {
    let mut bytes = vec![0xee; pitch * h];
    for y in 0..h {
        for x in 0..w {
            bytes[y * pitch + 4 * x..y * pitch + 4 * x + 4].copy_from_slice(&px(x, y));
        }
    }
    bytes
}

/// Nothing drawn (zeros): all black and see-through, nothing rough.
#[test]
fn zeros_are_black_and_clear_and_smooth() {
    let m = measure(RGBA8, 4, 4, 4, 16, &[0; 64]).unwrap();
    assert_eq!((m.black, m.clear, m.noise, m.rough), (1000, 1000, 0, 0));
}

/// Specks: every neighbour pair differs by the whole range.
#[test]
fn a_checkerboard_is_all_rough() {
    let bytes = image(8, 8, 32, |x, y| {
        if (x + y) % 2 == 0 {
            [255, 255, 255, 255]
        } else {
            [0, 0, 0, 255]
        }
    });
    let m = measure(RGBA8, 4, 8, 8, 32, &bytes).unwrap();
    assert_eq!((m.black, m.clear, m.noise, m.rough), (500, 0, 2550, 1000));
}

/// The fingerprint reads the pixels, not the row padding, and changes
/// with one pixel.
#[test]
fn the_print_is_of_the_pixels_alone() {
    let px = |x: usize, y: usize| [x as u8, y as u8, 7, 255];
    let a = measure(RGBA8, 4, 3, 2, 12, &image(3, 2, 12, px)).unwrap();
    let b = measure(RGBA8, 4, 3, 2, 256, &image(3, 2, 256, px)).unwrap();
    assert_eq!(a.print, b.print);
    let mut c = image(3, 2, 12, px);
    c[5] ^= 1;
    assert_ne!(measure(RGBA8, 4, 3, 2, 12, &c).unwrap().print, a.print);
    assert!(measure(RGBA8, 4, 3, 2, 12, &c[..20]).is_none());
}

/// The other formats colour targets have.
#[test]
fn formats_decode_to_rgba() {
    assert_eq!(decode(87, &[1, 2, 3, 4]), ([3, 2, 1, 4], true));
    assert_eq!(decode(88, &[1, 2, 3, 4]), ([3, 2, 1, 255], false));
    assert_eq!(
        decode(24, &u32::MAX.to_le_bytes()),
        ([255, 255, 255, 255], true)
    );
    let one = 0x3c00u16.to_le_bytes();
    assert_eq!(
        decode(10, &[one, one, [0, 0], one].concat()),
        ([255, 255, 0, 255], true)
    );
    assert_eq!(
        decode(41, &0.5f32.to_le_bytes()),
        ([128, 128, 128, 255], false)
    );
    assert_eq!(
        (
            pixel_bytes(28),
            pixel_bytes(10),
            pixel_bytes(40),
            pixel_bytes(99)
        ),
        (Some(4), Some(8), None, None)
    );
}
