use super::*;

/// The switch's values: 1 and 2 on, anything else off.
#[test]
fn the_switch_has_two_levels() {
    assert_eq!(mode_of(Some("1")), 1);
    assert_eq!(mode_of(Some("2")), 2);
    for off in [None, Some("0"), Some("3"), Some(""), Some("yes")] {
        assert_eq!(mode_of(off), 0, "{off:?}");
    }
}

/// A first copy is said for a texture 256 texels wide or more, and for
/// every replaced one.
#[test]
fn first_copies_of_wide_or_replaced_textures_are_said() {
    assert!(first::said(256, false));
    assert!(first::said(2048, false));
    assert!(!first::said(255, false));
    assert!(first::said(64, true));
}

/// An upload is found from other lists until it is forgotten, and not
/// from its own.
#[test]
fn an_upload_is_found_from_other_lists_until_forgotten() {
    let mut n = Noted::default();
    n.note(7, 1, 100);
    n.note(7, 2, 200);
    assert_eq!(n.elsewhere(7, 100), vec![200]);
    assert_eq!(n.elsewhere(7, 300), vec![100, 200]);
    n.forget(7, 2);
    assert_eq!(n.elsewhere(7, 100), Vec::<usize>::new());
    n.forget(7, 1);
    assert_eq!(n.elsewhere(7, 300), Vec::<usize>::new());
    assert!(n.0.is_empty());
}

/// Dropping an upload unnotes it, whether its list ran or not.
#[test]
fn a_dropped_upload_is_no_longer_noted() {
    let id = IDS.fetch_add(1, Relaxed);
    with(|n| n.note(0x55, id, 1));
    assert_eq!(with(|n| n.elsewhere(0x55, 2)), vec![1]);
    drop(Upload { texture: 0x55, id, host: 0, list: 0 });
    assert_eq!(with(|n| n.elsewhere(0x55, 2)), Vec::<usize>::new());
}

/// The step of an upload keeps it noted while its list waits, and
/// unnotes it when it runs or when it is dropped unrun.
#[test]
fn an_upload_stays_noted_until_its_step_runs_or_is_dropped() {
    for run in [true, false] {
        let id = IDS.fetch_add(1, Relaxed);
        with(|n| n.note(0x66, id, 1));
        let step = until_done(Upload { texture: 0x66, id, host: 0, list: 0 });
        assert_eq!(
            with(|n| n.elsewhere(0x66, 2)),
            vec![1],
            "noted while the list waits"
        );
        if run {
            step();
        }
        drop(step);
        assert_eq!(with(|n| n.elsewhere(0x66, 2)), Vec::<usize>::new());
    }
}
