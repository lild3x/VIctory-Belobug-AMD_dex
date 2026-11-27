use super::super::super::{
    A, B, DOWN, KeyState, LEFT, LEFT_SHOULDER, LEFT_STICK, MENU, PadState, RIGHT, RIGHT_SHOULDER,
    RIGHT_STICK, UP, VIEW, X, Y,
};
use super::{Extras, MOUSE_LEFT, MOUSE_MIDDLE, MOUSE_RIGHT, pad};

fn press(keys: &[u8], extras: Extras) -> PadState {
    let keys: Vec<KeyState> = keys
        .iter()
        .map(|&virtual_key| KeyState {
            virtual_key,
            ..Default::default()
        })
        .collect();
    pad(&keys, extras)
}

fn buttons(bits: u32) -> PadState {
    PadState {
        buttons: bits,
        ..Default::default()
    }
}

/// The whole layout, written out apart from the table: key, pad button.
const LAYOUT: [(u8, u32); 21] = [
    (0x20, X), // Space: jump
    (0x0D, A), // Enter (the scripted keys' A)
    (0xA2, LEFT_STICK), // left Ctrl: crouch
    (0x08, B), // Backspace
    (b'R', B), // reload/melee
    (b'X', X),
    (b'E', RIGHT), // interact
    (b'F', Y),
    (b'Y', Y),
    (0x09, LEFT_SHOULDER),  // Tab: weapon wheel
    (b'Q', RIGHT_SHOULDER), // cover
    (0xA0, A),              // left Shift: sprint
    (b'C', RIGHT_STICK),    // look behind
    (b'H', RIGHT_STICK),
    (b'M', VIEW), // map
    (0x1B, MENU), // Esc: pause
    (b'P', MENU),
    (0x26, UP), // arrows: D-pad
    (0x28, DOWN),
    (0x25, LEFT),
    (0x27, RIGHT),
];

/// Keys that move a stick or a trigger rather than press a button.
const AXES: [u8; 9] = *b"WASDIJKLZ";

#[test]
fn every_key_presses_its_button_and_no_other_key_does() {
    for (vk, bit) in LAYOUT {
        assert_eq!(press(&[vk], Extras::default()), buttons(bit), "key {vk:#x}");
    }
    for vk in 0..=u8::MAX {
        if !LAYOUT.iter().any(|&(k, _)| k == vk) && !AXES.contains(&vk) {
            assert_eq!(
                press(&[vk], Extras::default()),
                PadState::default(),
                "key {vk:#x}"
            );
        }
    }
}

#[test]
fn keys_move_the_sticks_and_z_pulls_the_left_trigger() {
    let none = Extras::default();
    let p = press(b"WDJK", none);
    assert_eq!(
        (p.left_x, p.left_y, p.right_x, p.right_y),
        (1.0, 1.0, -1.0, -1.0)
    );
    let p = press(b"ASLIZ", none);
    assert_eq!(
        (p.left_x, p.left_y, p.right_x, p.right_y),
        (-1.0, -1.0, 1.0, 1.0)
    );
    assert_eq!((p.left_trigger, p.right_trigger), (1.0, 0.0));
    assert_eq!(press(b"WSAD", none), PadState::default());
}

#[test]
fn mouse_buttons_shoot_aim_and_look_behind() {
    let p = press(
        &[],
        Extras {
            buttons: MOUSE_LEFT,
            ..Default::default()
        },
    );
    assert_eq!(
        p,
        PadState {
            right_trigger: 1.0,
            ..Default::default()
        }
    );
    let p = press(
        &[],
        Extras {
            buttons: MOUSE_RIGHT,
            ..Default::default()
        },
    );
    assert_eq!(
        p,
        PadState {
            left_trigger: 1.0,
            ..Default::default()
        }
    );
    let p = press(
        &[],
        Extras {
            buttons: MOUSE_MIDDLE,
            ..Default::default()
        },
    );
    assert_eq!(p, buttons(RIGHT_STICK));
}

#[test]
fn driving_mode_adds_the_triggers_to_w_and_s() {
    let off = press(b"W", Extras::default());
    assert_eq!((off.left_y, off.right_trigger), (1.0, 0.0));
    let drive = Extras {
        drive: true,
        ..Default::default()
    };
    let p = press(b"W", drive);
    assert_eq!((p.left_y, p.right_trigger, p.left_trigger), (1.0, 1.0, 0.0));
    let p = press(b"S", drive);
    assert_eq!(
        (p.left_y, p.right_trigger, p.left_trigger),
        (-1.0, 0.0, 1.0)
    );
    assert_eq!(press(&[], drive), PadState::default());
}

#[test]
fn the_mouse_and_i_j_k_l_share_the_right_stick() {
    let look = Extras {
        look: [0.5, -0.25],
        ..Default::default()
    };
    let p = press(&[], look);
    assert_eq!((p.right_x, p.right_y), (0.5, -0.25));
    let p = press(b"LI", look);
    assert_eq!((p.right_x, p.right_y), (1.0, 0.75), "summed, at most full");
    let p = press(b"J", look);
    assert_eq!(p.right_x, -0.5);
}
