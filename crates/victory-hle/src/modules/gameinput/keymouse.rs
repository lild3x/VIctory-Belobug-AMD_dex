//! Flamingo: the stand-in pad played with mouse and keyboard, laid out as a
//! PC game ([`layout`]). The mouse is the right stick ([`look`]); its travel
//! is turned into deflection when the title takes the pad's current reading
//! ([`refresh`]), not by the poll, so the camera turns by how far the mouse
//! moved however rarely the title looks. While the mouse is the title's
//! ([`capture`]) the cursor is confined to its window and hidden; [`host`]
//! does the host's side on a thread of its own. Only for the stand-in pad:
//! with a real pad connected nothing of this runs, but with one pad (the
//! parent's `one_pad`) the stand-in is always there and its readings keep
//! the host pads' part.
//!
//! The parent file only calls in: [`pad`] (the stand-in pad's state),
//! [`refresh`] (before the current reading), [`start`] (with the poll), and
//! the title window's procedure calls [`hides_cursor`].

mod capture;
#[cfg(windows)]
mod cursor;
#[cfg(windows)]
mod host;
mod layout;
mod look;
mod params;
#[cfg(all(test, windows))]
mod probe;
#[cfg(test)]
mod tests;

use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::{LazyLock, Mutex};

use super::{
    DEVICES, Device, FALLBACK, GAMEPAD_KIND, Hub, KEYBOARD, KeyState, PadState, State, Value, lock,
    merged, now,
};
#[cfg(windows)]
pub(crate) use cursor::hides_cursor;
use layout::Extras;
use look::{Look, Params};

/// What the host side and the readings share.
struct Shared {
    /// Mouse travel not yet looked at (counts, x right, y down).
    moved: Mutex<[i64; 2]>,
    buttons: AtomicU8,
    drive: AtomicBool,
    captured: AtomicBool,
    view: Mutex<View>,
}

/// The look, and the newest stand-in reading the title was handed as its
/// current one (its sequence).
struct View {
    look: Look,
    seen: u64,
}

static SHARED: Shared = Shared::new();
static PARAMS: LazyLock<Params> = LazyLock::new(Params::from_env);

impl Shared {
    const fn new() -> Shared {
        Shared {
            moved: Mutex::new([0; 2]),
            buttons: AtomicU8::new(0),
            drive: AtomicBool::new(false),
            captured: AtomicBool::new(false),
            view: Mutex::new(View { look: Look::new(), seen: 0 }),
        }
    }

    /// Mouse travel from the host.
    #[cfg_attr(not(any(windows, test)), allow(dead_code))]
    fn add(&self, x: i32, y: i32) {
        let mut moved = lock(&self.moved);
        moved[0] += i64::from(x);
        moved[1] += i64::from(y);
    }

    fn take_moved(&self) -> [i64; 2] {
        std::mem::take(&mut *lock(&self.moved))
    }

    /// The mouse was let go: no travel, no deflection, no buttons.
    #[cfg_attr(not(windows), allow(dead_code))]
    fn let_go(&self) {
        self.take_moved();
        self.buttons.store(0, Ordering::Relaxed);
        lock(&self.view).look.reset();
    }

    fn extras(&self, look: [f32; 2]) -> Extras {
        Extras {
            buttons: self.buttons.load(Ordering::Relaxed),
            drive: self.drive.load(Ordering::Relaxed),
            look,
        }
    }
}

/// The stand-in pad for `keys` held down, with the mouse as it is now.
pub(super) fn pad(keys: &[KeyState]) -> PadState {
    pad_with(&SHARED, keys)
}

fn pad_with(shared: &Shared, keys: &[KeyState]) -> PadState {
    let look = lock(&shared.view).look.held();
    layout::pad(keys, shared.extras(look))
}

/// Starts the host side (cursor capture, mouse travel) for `hub`.
pub(super) fn start(hub: &'static Hub) {
    #[cfg(windows)]
    host::start(move || hub.state().slots[FALLBACK].connected);
    #[cfg(not(windows))]
    let _ = hub;
}

/// Before the title is handed its current reading of `kind` from `device`
/// (null for any): if that can be the stand-in pad's, the mouse travel since
/// its last one becomes the right stick.
pub(super) fn refresh(hub: &Hub, state: &mut State, kind: u32, device: *const Device) {
    let stand_in = device.is_null() || hub.index(device) == Some(FALLBACK);
    if stand_in && PARAMS.enabled {
        refresh_with(state, &hub.devices, kind, &SHARED, &PARAMS, now());
    }
}

/// [`refresh`] at `now` (µs). The newest stand-in reading takes the new
/// deflection in place while no one was ever handed it (it is the one a key
/// change made since the title's last look), so the title's "previous of
/// current" still finds the key change; otherwise a reading is added.
fn refresh_with(
    state: &mut State,
    devices: &[Device; DEVICES],
    kind: u32,
    shared: &Shared,
    p: &Params,
    now: u64,
) {
    if kind & GAMEPAD_KIND == 0 || !state.slots[FALLBACK].connected {
        return;
    }
    let Some(Value::Keys(keys)) = state.slots[KEYBOARD].history.back().map(|r| &r.value) else {
        return;
    };
    let keys = keys.clone();
    let mut view = lock(&shared.view);
    let look = view.look.take(shared.take_moved(), now, p);
    let own = layout::pad(&keys, shared.extras(look));
    let want = Value::Pad(state.host_pads.map_or(own, |host| merged(own, host)));
    let slot = &mut state.slots[FALLBACK];
    let mut stamp = now;
    if let Some(newest) = slot.history.back() {
        if newest.value == want {
            view.seen = newest.sequence;
            return;
        }
        // Under the state lock: one count is the history's, so the title
        // holds none and cannot get one meanwhile.
        if newest.sequence > view.seen && newest.refs.load(Ordering::Acquire) == 1 {
            stamp = newest.timestamp;
            slot.history.pop_back();
            slot.sequence -= 1;
        }
    }
    state.update(devices, FALLBACK, Some(want), stamp, &mut Vec::new());
    view.seen = state.slots[FALLBACK].sequence;
}
