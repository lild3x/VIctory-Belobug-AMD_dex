use super::*;

fn playing() -> Seen {
    Seen {
        enabled: true,
        stand_in: true,
        focused: true,
        ..Default::default()
    }
}

#[test]
fn the_mouse_is_taken_only_with_focus_the_stand_in_and_the_setting() {
    let mut c = Capture::default();
    let out = c.step(&playing());
    assert_eq!((out.captured, out.changed), (true, true));
    assert!(!c.step(&playing()).changed);
    let lost = c.step(&Seen {
        focused: false,
        ..playing()
    });
    assert_eq!(
        (lost.captured, lost.changed),
        (false, true),
        "Alt+Tab lets go at once"
    );
    assert!(c.step(&playing()).captured, "focus back takes it again");
    assert!(
        !c.step(&Seen {
            stand_in: false,
            ..playing()
        })
        .captured,
        "a real pad"
    );
    assert!(
        !c.step(&Seen {
            enabled: false,
            ..playing()
        })
        .captured
    );
}

#[test]
fn f8_lets_go_and_takes_again_and_focus_back_takes_again() {
    let mut c = Capture::default();
    c.step(&playing());
    let f8 = Seen {
        f8: true,
        ..playing()
    };
    assert!(!c.step(&f8).captured);
    assert!(!c.step(&playing()).captured);
    assert!(c.step(&f8).captured);
    c.step(&playing());
    c.step(&f8);
    c.step(&Seen {
        focused: false,
        ..playing()
    });
    assert!(c.step(&playing()).captured);
    // Without focus F8 does nothing.
    assert!(
        !c.step(&Seen {
            focused: false,
            f8: true,
            ..playing()
        })
        .captured
    );
    assert!(c.step(&playing()).captured);
}

#[test]
fn f7_works_with_the_mouse_off() {
    let mut c = Capture::default();
    let off = Seen {
        enabled: false,
        f7: true,
        buttons: 1,
        ..playing()
    };
    let out = c.step(&off);
    assert_eq!((out.captured, out.drive, out.buttons), (false, Some(true), 0));
}

#[test]
fn f7_turns_driving_mode_over() {
    let mut c = Capture::default();
    let f7 = Seen {
        f7: true,
        ..playing()
    };
    assert_eq!(c.step(&f7).drive, Some(true));
    assert_eq!(c.step(&playing()).drive, None);
    assert_eq!(c.step(&f7).drive, Some(false));
    c.step(&playing());
    assert_eq!(
        c.step(&Seen {
            focused: false,
            ..f7
        })
        .drive,
        None
    );
}

#[test]
fn buttons_count_only_while_captured_and_not_the_focusing_click() {
    let mut c = Capture::default();
    let click = Seen {
        buttons: 1,
        ..playing()
    };
    c.step(&Seen {
        focused: false,
        ..click
    });
    assert_eq!(
        c.step(&click).buttons,
        0,
        "the click that focused the window"
    );
    assert_eq!(
        c.step(&Seen {
            buttons: 3,
            ..playing()
        })
        .buttons,
        2
    );
    assert_eq!(c.step(&playing()).buttons, 0);
    assert_eq!(c.step(&click).buttons, 1);
    assert_eq!(
        c.step(&Seen {
            stand_in: false,
            ..click
        })
        .buttons,
        0
    );
}

#[test]
fn presses_count_once_and_a_quick_tap_between_looks_too() {
    let mut p = Presses::default();
    p.key(0, true);
    p.key(0, true); // the key's repeat
    assert_eq!(p.take(), [true, false]);
    assert_eq!(p.take(), [false, false], "held is not pressed again");
    p.key(0, false);
    p.key(1, true);
    p.key(1, false);
    assert_eq!(p.take(), [false, true], "down and up before the look");
    p.key(0, true);
    assert_eq!(p.take(), [true, false]);
}

#[test]
fn the_mouse_is_the_windows_while_it_is_moved_or_sized() {
    // A click on the title bar of a window that had no focus: focus comes
    // with a button down outside the client area, then the system's loop
    // that moves the window, then the button goes up.
    let mut c = Capture::default();
    let grab = Seen { buttons: 1, outside_held: true, ..playing() };
    let out = c.step(&grab);
    assert_eq!((out.captured, out.buttons), (false, 0), "the click that starts it does not take the mouse");
    assert!(!c.step(&Seen { moving: true, ..grab }).captured, "nor while the window moves");
    assert!(!c.step(&Seen { moving: true, ..playing() }).captured);
    let out = c.step(&playing());
    assert_eq!((out.captured, out.changed), (true, true), "taken once the window is let go");
    // Taken already: a button held with the cursor outside does not let go,
    // the system's loop does.
    assert!(c.step(&grab).captured);
    assert!(!c.step(&Seen { moving: true, ..playing() }).captured);
    assert!(c.step(&playing()).captured);
}

#[test]
fn f8_stays_let_go_through_a_move_of_the_window() {
    let mut c = Capture::default();
    c.step(&playing());
    assert!(!c.step(&Seen { f8: true, ..playing() }).captured);
    assert!(!c.step(&Seen { moving: true, ..playing() }).captured);
    assert!(!c.step(&playing()).captured, "F8 let it go: moving the window does not take it again");
}
