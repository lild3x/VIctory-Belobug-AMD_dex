use super::*;

#[test]
fn settings_come_from_the_environment_and_bad_ones_keep_the_default() {
    let from = |pairs: &[(&str, &str)]| {
        Params::parse(|name| pairs.iter().find(|p| p.0 == name).map(|p| p.1.to_string()))
    };
    assert_eq!(from(&[]), Params::default());
    let set = from(&[
        ("FLAMINGO_MOUSE_SENS", " 2.5 "),
        ("FLAMINGO_MOUSE_DEADZONE", "0.1"),
        ("FLAMINGO_MOUSE_INVERT_Y", "1"),
    ]);
    assert_eq!(
        set,
        Params {
            enabled: true,
            sens: 2.5,
            deadzone: 0.1,
            invert_y: true
        }
    );
    assert!(!from(&[("FLAMINGO_MOUSE", "0")]).enabled);
    for bad in ["NaN", "inf", "-1", "0", "100", "fast", ""] {
        assert_eq!(
            from(&[("FLAMINGO_MOUSE_SENS", bad)]),
            Params::default(),
            "{bad:?}"
        );
    }
    for bad in ["NaN", "-inf", "-0.1", "0.95", "fast"] {
        assert_eq!(
            from(&[("FLAMINGO_MOUSE_DEADZONE", bad)]),
            Params::default(),
            "{bad:?}"
        );
    }
    assert!(from(&[("FLAMINGO_MOUSE", "yes")]).enabled);
    assert!(!from(&[("FLAMINGO_MOUSE_INVERT_Y", "2")]).invert_y);
}
