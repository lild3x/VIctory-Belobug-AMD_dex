//! When the mouse is the title's: the stand-in pad is there (no real pad),
//! the title's window has focus and the player has not let the mouse go
//! (F8). F7 turns driving mode on and off. Pure, so the host side
//! ([`super::cursor`]) only reads keys and applies what comes out.

/// What the host sees at one look.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Seen {
    /// `FLAMINGO_MOUSE` is not 0.
    pub enabled: bool,
    /// The stand-in pad is connected: no XInput pad, no DualSense.
    pub stand_in: bool,
    /// The foreground window is ours.
    pub focused: bool,
    /// F7 and F8 pressed since the last look ([`Presses`]).
    pub f7: bool,
    pub f8: bool,
    /// Mouse buttons held down (`layout::MOUSE_*`).
    pub buttons: u8,
    /// The player is moving or sizing the window, or has a menu of it open:
    /// the mouse is the window's meanwhile.
    pub moving: bool,
    /// A mouse button is held down with the cursor outside the client area
    /// (the title bar, a border, another window).
    pub outside_held: bool,
}

/// What follows from it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Outcome {
    pub captured: bool,
    /// Captured now and not at the look before, or the other way round.
    pub changed: bool,
    /// Driving mode, when F7 just turned it over.
    pub drive: Option<bool>,
    /// Mouse buttons for the stand-in pad.
    pub buttons: u8,
}

#[derive(Debug, Default)]
pub(crate) struct Capture {
    /// Let go with F8; focus coming back takes the mouse again.
    released: bool,
    focused: bool,
    drive: bool,
    captured: bool,
    /// Buttons held when the mouse was taken (the click that focused the
    /// window): they count once let go and pressed again.
    ignored: u8,
}

impl Capture {
    /// One look.
    pub(crate) fn step(&mut self, seen: &Seen) -> Outcome {
        if seen.focused && !self.focused {
            self.released = false;
        }
        let (f7, f8) = (seen.focused && seen.f7, seen.focused && seen.f8);
        self.focused = seen.focused;
        self.released ^= f8;
        if f7 {
            self.drive = !self.drive;
        }
        // Not while the window is moved or sized, and not taken by the click
        // that starts it: a click on the title bar gives the window focus, the
        // cursor was confined to the client area below it, the window being
        // dragged followed the cursor down, and so on to the bottom of the
        // screen (Windows 11, 2026-11-26). Once taken, a button held with the
        // cursor outside does not let go (a confinement that comes late).
        let at_window = seen.moving || (seen.outside_held && !self.captured);
        let captured = seen.enabled && seen.stand_in && seen.focused && !self.released && !at_window;
        let changed = captured != self.captured;
        self.captured = captured;
        self.ignored = if captured {
            self.ignored & seen.buttons
        } else {
            seen.buttons
        };
        Outcome {
            captured,
            changed,
            drive: f7.then_some(self.drive),
            buttons: if captured {
                seen.buttons & !self.ignored
            } else {
                0
            },
        }
    }
}

/// F7 and F8 presses from the keyboard's own transitions (raw input): a
/// press and release between two looks still counts, which the key's state
/// at the look would miss when Wine hands over a window's events in one go.
#[derive(Debug, Default)]
pub(crate) struct Presses {
    held: [bool; 2],
    pressed: [bool; 2],
}

impl Presses {
    /// Key `index` (0 F7, 1 F8) went down or up; a repeat is no press.
    pub(crate) fn key(&mut self, index: usize, down: bool) {
        if down && !self.held[index] {
            self.pressed[index] = true;
        }
        self.held[index] = down;
    }

    /// The presses since the last call: F7, F8.
    pub(crate) fn take(&mut self) -> [bool; 2] {
        std::mem::take(&mut self.pressed)
    }
}

#[cfg(test)]
mod tests;
