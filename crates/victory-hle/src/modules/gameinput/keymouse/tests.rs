//! The mouse's deflection reaching the title's readings.

use super::super::{
    A, DEVICES, Device, FALLBACK, GAMEPAD_KIND, KEYBOARD_KIND, KeyState, PADS, PadState, Slot,
    State, Value,
};
use super::{Params, Shared, refresh_with};

const MS: u64 = 1000;

struct Rig {
    devices: [Device; DEVICES],
    state: State,
    shared: Shared,
    p: Params,
}

impl Rig {
    /// The stand-in pad at rest, its newest reading already looked at once.
    fn new() -> Rig {
        let mut rig = Rig {
            devices: std::array::from_fn(Device::new),
            state: State {
                slots: std::array::from_fn(|_| Slot::default()),
                callbacks: Vec::new(),
                pending: Vec::new(),
                running: Vec::new(),
                host_pads: None,
            },
            shared: Shared::new(),
            p: Params::default(),
        };
        rig.poll(&[]);
        rig.read(0);
        rig
    }

    fn poll(&mut self, keys: &[u8]) {
        let keys = keys.iter().map(|&virtual_key| KeyState {
            virtual_key,
            ..Default::default()
        });
        self.state
            .poll(&self.devices, true, [None; PADS], keys.collect());
    }

    /// The title's current reading at `at` ms: sequence and pad.
    fn read(&mut self, at: u64) -> (u64, PadState) {
        refresh_with(
            &mut self.state,
            &self.devices,
            GAMEPAD_KIND,
            &self.shared,
            &self.p,
            at * MS,
        );
        self.newest()
    }

    fn newest(&self) -> (u64, PadState) {
        let newest = self.state.slots[FALLBACK]
            .history
            .back()
            .map(|r| (r.sequence, &r.value));
        match newest {
            Some((sequence, Value::Pad(pad))) => (sequence, *pad),
            _ => panic!("no stand-in reading"),
        }
    }
}

#[test]
fn mouse_travel_becomes_the_right_stick_at_the_titles_reading() {
    let mut rig = Rig::new();
    let (first, _) = rig.newest();
    rig.shared.add(30, -30);
    let (sequence, pad) = rig.read(100);
    assert_eq!(sequence, first + 1);
    assert!(pad.right_x > 0.24 && pad.right_y > 0.24, "{pad:?}");
    // The poll keeps what the title saw, so it adds no reading of its own.
    assert_eq!(super::pad_with(&rig.shared, &[]), pad);
    // Still, then: back to rest at the next reading.
    let (_, pad) = rig.read(200);
    assert_eq!((pad.right_x, pad.right_y), (0.0, 0.0));
}

#[test]
fn readings_close_together_add_nothing() {
    let mut rig = Rig::new();
    rig.shared.add(60, 0);
    let looked = rig.read(100);
    rig.shared.add(5, 0);
    assert_eq!(rig.read(101), looked);
    let (_, pad) = rig.read(200);
    assert!(
        pad.right_x > 0.24 && pad.right_x < looked.1.right_x,
        "the 5 counts: {pad:?}"
    );
}

#[test]
fn a_key_change_not_yet_seen_takes_the_look_so_its_edge_stays() {
    let mut rig = Rig::new();
    let (rest, _) = rig.newest();
    let enter = 0x0D;
    rig.poll(&[enter]);
    let (pressed, at) = (
        rig.newest().0,
        rig.state.slots[FALLBACK]
            .history
            .back()
            .map(|r| r.timestamp),
    );
    rig.shared.add(30, 0);
    let (sequence, pad) = rig.read(100);
    assert_eq!(sequence, pressed, "the same reading, not one more");
    assert_eq!(pad.buttons, A);
    assert!(pad.right_x > 0.24);
    let history = &rig.state.slots[FALLBACK].history;
    assert_eq!(history.back().map(|r| r.timestamp), at);
    assert_eq!(history.iter().rev().nth(1).map(|r| r.sequence), Some(rest));
}

#[test]
fn a_reading_already_handed_out_is_never_changed() {
    let mut rig = Rig::new();
    rig.shared.add(30, 0);
    let (seen, pad) = rig.read(100);
    // The title let go of it; still it saw it: a new one follows.
    rig.shared.add(-30, 0);
    let (sequence, _) = rig.read(200);
    assert_eq!(sequence, seen + 1);
    let kept = rig.state.slots[FALLBACK]
        .history
        .iter()
        .find(|r| r.sequence == seen);
    assert!(kept.is_some_and(|r| r.value == Value::Pad(pad)));
    // A reading the title holds (walked to, not current) is not changed.
    rig.poll(&[0x20]);
    let held = rig.state.slots[FALLBACK].history.back().map(|r| r.share());
    rig.shared.add(30, 0);
    let (sequence, _) = rig.read(300);
    assert_eq!(sequence, seen + 3);
    if let Some(r) = held {
        super::super::reading_release(r);
    }
}

#[test]
fn only_the_stand_in_pads_readings_take_the_mouse() {
    let mut rig = Rig::new();
    rig.shared.add(30, 0);
    let before = rig.newest();
    refresh_with(
        &mut rig.state,
        &rig.devices,
        KEYBOARD_KIND,
        &rig.shared,
        &rig.p,
        100 * MS,
    );
    assert_eq!(rig.newest(), before);
    // A real pad shown as its own: the stand-in is gone and the travel
    // stays unread.
    rig.state.poll(
        &rig.devices,
        false,
        [Some(PadState::default()), None, None, None],
        Vec::new(),
    );
    refresh_with(
        &mut rig.state,
        &rig.devices,
        GAMEPAD_KIND,
        &rig.shared,
        &rig.p,
        200 * MS,
    );
    assert_eq!(*rig.shared.moved.lock().unwrap(), [30, 0]);
}

#[test]
fn with_one_pad_a_host_pad_keeps_its_part_at_the_titles_reading() {
    let mut rig = Rig::new();
    let host = PadState {
        buttons: A,
        left_y: -0.5,
        ..Default::default()
    };
    rig.state.poll(
        &rig.devices,
        true,
        [Some(host), None, None, None],
        Vec::new(),
    );
    rig.shared.add(30, -30);
    let (_, pad) = rig.read(100);
    assert_eq!(pad.buttons & A, A, "{pad:?}");
    assert_eq!(pad.left_y, -0.5);
    assert!(pad.right_x > 0.24 && pad.right_y > 0.24, "{pad:?}");
}
