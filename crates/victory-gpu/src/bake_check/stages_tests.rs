use super::*;

/// The later looks are due 2, 8 and 30 frames after the copy, each
/// once, the earliest first.
#[test]
fn later_looks_are_due_in_turn() {
    let none = [true, false, false, false];
    assert_eq!(due_look(none, 100, 101), None);
    assert_eq!(due_look(none, 100, 102), Some(1));
    assert_eq!(due_look(none, 100, 140), Some(1));
    assert_eq!(due_look([true, true, false, false], 100, 107), None);
    assert_eq!(due_look([true, true, false, false], 100, 108), Some(2));
    assert_eq!(due_look([true, true, true, false], 100, 130), Some(3));
    assert_eq!(due_look([true; 4], 100, 1000), None);
}

/// The light check follows destinations 512 texels wide and more; the
/// whole one all of them.
#[test]
fn the_light_check_follows_wide_destinations() {
    assert!(!followed(256, false));
    assert!(!followed(511, false));
    assert!(followed(512, false));
    assert!(followed(2048, false));
    assert!(followed(64, true));
}
