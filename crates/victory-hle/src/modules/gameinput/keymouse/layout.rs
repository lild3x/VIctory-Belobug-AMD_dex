//! The stand-in pad's keys, laid out as a PC game lays them out: W A S D
//! move, the mouse looks (`super::look`), Space jumps, the mouse buttons
//! shoot and aim. README lists them. Driving mode (F7) adds the triggers a
//! car needs to W and S.

use super::super::{
    A, B, DOWN, KeyState, LEFT, LEFT_SHOULDER, LEFT_STICK, MENU, PadState, RIGHT, RIGHT_SHOULDER,
    RIGHT_STICK, UP, VIEW, X, Y,
};

/// Mouse buttons held, as [`Extras::buttons`] has them.
pub(crate) const MOUSE_LEFT: u8 = 0x1;
pub(crate) const MOUSE_RIGHT: u8 = 0x2;
pub(crate) const MOUSE_MIDDLE: u8 = 0x4;

/// Virtual keys the table names.
const SPACE: u8 = 0x20;
const ENTER: u8 = 0x0D;
const BACKSPACE: u8 = 0x08;
const TAB: u8 = 0x09;
const ESC: u8 = 0x1B;
const LEFT_SHIFT: u8 = 0xA0;
const LEFT_CTRL: u8 = 0xA2;

/// (virtual key, button). Several keys may press one button: the PC
/// player's key and the one the earlier table had (Enter, Backspace, X, Y,
/// H), which the scripted keys of timing runs still press. Sticks and
/// triggers are in [`pad`]: W A S D, I J K L, Z, the mouse.
const BUTTONS: [(u8, u32); 21] = [
    (SPACE, X),
    (ENTER, A),
    (LEFT_CTRL, LEFT_STICK),
    (BACKSPACE, B),
    (b'R', B),
    (b'X', X),
    (b'E', RIGHT),
    (b'F', Y),
    (b'Y', Y),
    (TAB, LEFT_SHOULDER),
    (b'Q', RIGHT_SHOULDER),
    (LEFT_SHIFT, A),
    (b'C', RIGHT_STICK),
    (b'H', RIGHT_STICK),
    (b'M', VIEW),
    (ESC, MENU),
    (b'P', MENU),
    (0x26, UP), // arrows
    (0x28, DOWN),
    (0x25, LEFT),
    (0x27, RIGHT),
];

/// What the stand-in pad takes besides the keys.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Extras {
    /// `MOUSE_*` bits; none unless the mouse is captured.
    pub buttons: u8,
    /// Driving mode: W also presses RT, S also LT.
    pub drive: bool,
    /// The mouse's right stick deflection, x and y (up positive).
    pub look: [f32; 2],
}

/// The stand-in pad for `keys` held down and `extras`.
pub(crate) fn pad(keys: &[KeyState], extras: Extras) -> PadState {
    let held = |vk: u8| keys.iter().any(|k| k.virtual_key == vk);
    let on = |vk: u8| if held(vk) { 1.0_f32 } else { 0.0 };
    let mouse = |bit: u8| if extras.buttons & bit != 0 { 1.0_f32 } else { 0.0 };
    let drive = |vk: u8| if extras.drive { on(vk) } else { 0.0 };
    let mut buttons = BUTTONS
        .iter()
        .filter(|(vk, _)| held(*vk))
        .fold(0, |all, (_, bit)| all | bit);
    if extras.buttons & MOUSE_MIDDLE != 0 {
        buttons |= RIGHT_STICK;
    }
    let [look_x, look_y] = extras.look;
    PadState {
        buttons,
        left_trigger: on(b'Z').max(mouse(MOUSE_RIGHT)).max(drive(b'S')),
        right_trigger: mouse(MOUSE_LEFT).max(drive(b'W')),
        left_x: on(b'D') - on(b'A'),
        left_y: on(b'W') - on(b'S'),
        right_x: (on(b'L') - on(b'J') + look_x).clamp(-1.0, 1.0),
        right_y: (on(b'I') - on(b'K') + look_y).clamp(-1.0, 1.0),
    }
}

#[cfg(test)]
mod tests;
