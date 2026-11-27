use super::*;

/// A plane's description laid out as the title lays it.
fn described(d: &Desc) -> Vec<u8> {
    let mut b = vec![0xeeu8; STRIDE];
    let mut put = |at: usize, v: &[u8]| b[at..at + v.len()].copy_from_slice(v);
    put(0, &d.token.to_le_bytes());
    put(8, &d.count.to_le_bytes());
    put(0x10, &d.resources.to_le_bytes());
    put(0x18, &d.sources.to_le_bytes());
    put(0x20, &d.placement.to_le_bytes());
    put(0x28, &d.color_space.to_le_bytes());
    put(0x2c, &d.filter.to_le_bytes());
    put(0x30, &d.extended_count.to_le_bytes());
    put(0x38, &d.extended.to_le_bytes());
    put(0x40, &d.flags.to_le_bytes());
    b
}

#[test]
fn a_plane_is_read_from_its_bytes() {
    let d = Desc {
        token: 0x1122_3344_5566_7788,
        count: 1,
        resources: 0x7ff0_1234_5678,
        sources: 0x7ff0_0000_1000,
        placement: 0x7ff0_0000_2000,
        color_space: 12,
        filter: 1,
        extended_count: 2,
        extended: 0x7ff0_0000_3000,
        flags: 0x80,
    };
    assert_eq!(Desc::parse(&described(&d)), Some(d));
}

#[test]
fn the_second_plane_starts_a_stride_on() {
    let first = Desc {
        token: 1,
        count: 1,
        resources: 0x1000,
        ..Desc::default()
    };
    let second = Desc {
        token: 1,
        count: 1,
        resources: 0x2000,
        flags: 4,
        ..Desc::default()
    };
    let bytes = [described(&first), described(&second)].concat();
    assert_eq!(Desc::parse(&bytes[STRIDE..]), Some(second));
}

#[test]
fn too_few_bytes_are_no_plane() {
    assert_eq!(Desc::parse(&[0; STRIDE - 1]), None);
}

#[test]
fn rectangles_are_read_from_their_bytes() {
    let ints: Vec<u8> = [0i32, 8, 1920, -1]
        .iter()
        .flat_map(|v| v.to_le_bytes())
        .collect();
    assert_eq!(rect(&ints), Some([0, 8, 1920, -1]));
    let floats: Vec<u8> = [0.0f32, 0.25, 1.0, 0.5]
        .iter()
        .flat_map(|v| v.to_le_bytes())
        .collect();
    assert_eq!(view_rect(&floats), Some([0.0, 0.25, 1.0, 0.5]));
    assert_eq!(rect(&ints[..15]), None);
}

#[test]
fn a_source_inside_the_texture_is_kept() {
    assert_eq!(
        source(Some([0, 0, 1600, 900]), 1920, 1080),
        [0, 0, 1600, 900]
    );
    assert_eq!(source(None, 3840, 2160), [0, 0, 3840, 2160]);
}

#[test]
fn a_source_empty_or_outside_is_the_whole_texture() {
    for r in [
        [0, 0, 0, 900],
        [10, 10, 5, 20],
        [-1, 0, 100, 100],
        [0, 0, 1921, 1080],
        [0, 0, 1920, 1081],
    ] {
        assert_eq!(source(Some(r), 1920, 1080), [0, 0, 1920, 1080], "{r:?}");
    }
}

#[test]
fn a_placement_is_a_part_of_the_window() {
    assert_eq!(
        placement(Some([0.0, 0.0, 1.0, 1.0]), 1920, 1080),
        [0.0, 0.0, 1920.0, 1080.0]
    );
    assert_eq!(
        placement(Some([0.25, 0.5, 0.75, 1.0]), 1920, 1080),
        [480.0, 540.0, 960.0, 540.0]
    );
    assert_eq!(placement(None, 1920, 1080), [0.0, 0.0, 1920.0, 1080.0]);
}

#[test]
fn a_placement_out_of_fractions_or_empty_is_the_whole_window() {
    for r in [
        [0.0, 0.0, 3840.0, 2160.0],
        [0.5, 0.0, 0.5, 1.0],
        [-0.1, 0.0, 1.0, 1.0],
        [0.0, f32::NAN, 1.0, 1.0],
    ] {
        assert_eq!(
            placement(Some(r), 1920, 1080),
            [0.0, 0.0, 1920.0, 1080.0],
            "{r:?}"
        );
    }
}

#[test]
fn the_shader_samples_the_source() {
    assert_eq!(
        sampled([0, 0, 3840, 2160], 3840, 2160),
        [0.0, 0.0, 1.0, 1.0]
    );
    assert_eq!(
        sampled([960, 540, 2880, 1620], 3840, 2160),
        [0.25, 0.25, 0.5, 0.5]
    );
}

#[test]
fn premultiplied_alpha_unless_straight_is_asked_for() {
    assert_eq!(Alpha::of(None), Alpha::Premultiplied);
    assert_eq!(Alpha::of(Some("premultiplied")), Alpha::Premultiplied);
    assert_eq!(Alpha::of(Some("straight")), Alpha::Straight);
    assert_eq!(Alpha::of(Some(" straight ")), Alpha::Straight);
}

#[test]
fn planes_after_the_first_go_over_it_in_the_arrays_order() {
    assert_eq!(order(3, None), (true, vec![1, 2]));
    assert_eq!(order(1, None), (true, vec![]));
}

#[test]
fn reversed_planes_all_go_over_black_from_the_last() {
    assert_eq!(order(3, Some("reversed")), (false, vec![2, 1, 0]));
}

#[test]
fn typeless_colour_textures_are_sampled_as_unorm_or_float() {
    assert_eq!(view_format(27), Some((28, false)));
    assert_eq!(view_format(90), Some((87, false)));
    assert_eq!(view_format(23), Some((24, false)));
    assert_eq!(view_format(9), Some((10, false)));
    assert_eq!(view_format(28), Some((28, false)));
    assert_eq!(view_format(29), Some((29, true)));
    assert_eq!(view_format(91), Some((91, true)));
    assert_eq!(view_format(19), None);
    assert_eq!(view_format(0), None);
}

#[test]
fn bytes_are_shown_in_groups_of_eight() {
    assert_eq!(
        hex(&[0, 1, 2, 3, 4, 5, 6, 7, 0xab, 0xcd]),
        "0001020304050607 abcd"
    );
    assert_eq!(hex(&[]), "");
}
