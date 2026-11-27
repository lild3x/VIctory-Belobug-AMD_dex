//! Tests of [`super`].

use std::time::Duration;

use super::*;

fn noted(slot: u32, frame: u64, print: u64) -> Noted {
    Noted {
        heap: 1,
        slot,
        at: u64::from(slot) << 16,
        len: 4096,
        print,
        got: Got::InPlace,
        baking: false,
        frame,
    }
}

/// A bake takes the slots noted in its frame and the two before, each once,
/// the newest first, up to its cap.
#[test]
fn a_bake_takes_the_newest_slots_of_its_frame_and_the_two_before() {
    let recent: VecDeque<Noted> = [
        noted(1, 7, 0),
        noted(2, 8, 0),
        noted(1, 10, 1),
        noted(3, 10, 0),
        noted(4, 11, 0),
    ]
    .into();
    let picked: Vec<_> = pick(&recent, 10, 8)
        .iter()
        .map(|n| (n.slot, n.frame))
        .collect();
    assert_eq!(picked, [(3, 10), (1, 10), (2, 8)]);
    assert_eq!(pick(&recent, 10, 2).len(), 2);
}

/// A list's later bakes of the frame add the slots it does not have yet,
/// up to the cap.
#[test]
fn a_list_merges_the_slots_of_its_later_bakes_once() {
    let mut into = vec![noted(1, 10, 0), noted(2, 10, 0)];
    merge(
        &mut into,
        vec![noted(2, 10, 5), noted(3, 10, 0), noted(4, 10, 0)],
        3,
    );
    assert_eq!(into.iter().map(|n| n.slot).collect::<Vec<_>>(), [1, 2, 3]);
}

/// The slots whose memory no longer has the noted fingerprint are found;
/// past the budget the rest are counted as not looked at.
#[test]
fn the_slots_whose_memory_changed_are_found_within_the_budget() {
    let slots = [noted(1, 10, 11), noted(2, 10, 22), noted(3, 10, 33)];
    let print = |at: u64, _: u64| if at == 2 << 16 { 99 } else { (at >> 16) * 11 };
    let (found, unlooked) = changed(&slots, print, Duration::from_secs(5));
    assert_eq!(
        (found.iter().map(|n| n.slot).collect::<Vec<_>>(), unlooked),
        (vec![2], 0)
    );
    let slow = |at: u64, len: u64| {
        std::thread::sleep(Duration::from_millis(2));
        print(at, len)
    };
    let (_, unlooked) = changed(&slots, slow, Duration::ZERO);
    assert!(unlooked >= 2, "{unlooked}");
}

/// A frame counts its slots and their changes once, by how they got their
/// bytes; the line after waits for all three looks.
#[test]
fn a_frame_counts_its_slots_and_changes_once() {
    let mut late = looks::Late::default();
    let listed = Noted {
        got: Got::Listed,
        baking: true,
        ..noted(2, 10, 0)
    };
    late.add(vec![noted(1, 10, 0), listed], vec![listed], 0, 1500);
    late.add(vec![listed, noted(3, 10, 0)], vec![listed], 4, 500);
    let line = late.line(10);
    assert!(
        line.contains("submitted=2 slots=3 (in_place=2 listed=1 ahead=0 bake_pass=1)"),
        "{line}"
    );
    let changed =
        "changed_before_submission=1 (in_place=0 listed=1 ahead=0 bake_pass=1) unlooked=4";
    assert!(line.contains(changed), "{line}");
    assert!(
        line.ends_with("first=[2l@0x20000+0x1000/f10] ms=2.0"),
        "{line}"
    );
    assert_eq!(late.line_after(10), None);
}
