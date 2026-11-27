//! Tests of [`super`].

use super::*;

/// A queue with slot 1 uploaded whole and due at frame 50 for its next
/// look, slot 2 waiting for its memory, slot 3 never looked at.
fn queue() -> (TextureQueue, u64) {
    let mut q = TextureQueue::default();
    for index in 1..=3 {
        q.written(index, 1, 0, false);
    }
    let write = |q: &TextureQueue, index: u32| {
        q.due(u64::MAX, 100)
            .iter()
            .find(|d| d.0 == index)
            .unwrap()
            .1
    };
    let w1 = write(&q, 1);
    q.recheck(1, w1, 50, (0x1000, 4096), 77, 2, 1);
    let w2 = write(&q, 2);
    q.later(2, w2, 1, 4);
    (q, w1)
}

/// The slots with a fingerprint are handed out whatever their due frame;
/// the others are not.
#[test]
fn every_fingerprinted_slot_is_handed_out_whatever_its_frame() {
    let (q, w1) = queue();
    assert_eq!(q.fingerprinted(), [(1, w1)]);
    assert_eq!(q.due_of(1), Some(50));
    assert_eq!(q.due_of(9), None);
    assert_eq!(q.prints(), [(1, 0x1000, 4096, 77, false)]);
}

/// A finished slot keeps its fingerprint until it is written, made due,
/// or taken out; one in the queue again is not kept as finished.
#[test]
fn finished_slots_keep_their_fingerprint_until_written() {
    let (mut q, w1) = queue();
    q.finished(1, (0x1000, 4096), 77);
    assert!(
        q.prints().iter().all(|p| !p.4),
        "slot 1 is still in the queue"
    );
    q.done(1, w1);
    q.finished(1, (0x1000, 4096), 77);
    q.finished(7, (0x9000, 512), 5);
    assert_eq!(
        q.prints(),
        [(1, 0x1000, 4096, 77, true), (7, 0x9000, 512, 5, true)]
    );
    q.written(1, 60, 0, false);
    q.changed(7, 60, 61);
    assert!(q.prints().is_empty());
    q.finished(8, (0xa000, 512), 6);
    q.remove(8);
    assert!(q.prints().is_empty());
}

/// Finished slots found changed are due at once, with a new write.
#[test]
fn finished_slots_found_changed_are_due_at_once() {
    let mut q = TextureQueue::default();
    q.finished(4, (0x1000, 4096), 9);
    let back = q.finished_changed(70, &[4, 5]);
    assert_eq!(back.len(), 1);
    assert_eq!(back[0].0, 4);
    assert!(q.due(70, 100).contains(&back[0]));
    assert!(q.prints().is_empty());
}

/// A slot may show its texture for a draw when the upload is earlier in
/// the draw's list, in a list submitted before, or ahead and landed; and,
/// trusted, in any list, but not ahead.
#[test]
fn a_waiting_slot_is_shown_only_after_its_upload() {
    let p = Pending {
        handle: 1,
        key: 2,
        list: 0x100,
        submitted: false,
        ahead: false,
        noted: 0,
    };
    assert!(p.safe(0x100, false, false));
    assert!(!p.safe(0x200, true, false));
    assert!(
        Pending {
            submitted: true,
            ..p
        }
        .safe(0x200, false, false)
    );
    assert!(p.safe(0x200, false, true), "trusted: in any list");
    let ahead = Pending {
        list: 0,
        ahead: true,
        ..p
    };
    assert!(!ahead.safe(0, false, false) && ahead.safe(0x200, true, false));
    assert!(!ahead.safe(0x200, false, true), "ahead: not trusted");
}

/// The waiting slots of one heap, marked submitted and forgotten by key.
#[test]
fn waiting_slots_are_kept_by_heap_and_key() {
    let mut s = Shows::default();
    let p = Pending {
        handle: 1,
        key: 2,
        list: 0x100,
        submitted: false,
        ahead: false,
        noted: 0,
    };
    s.note(10, 5, p);
    s.note(11, 5, Pending { key: 3, ..p });
    s.submitted(10, 5, 9);
    assert!(!s.of(10)[0].1.submitted, "another record's submission");
    s.submitted(10, 5, 2);
    assert!(s.of(10)[0].1.submitted);
    s.forget(10, 5, 3);
    assert_eq!(s.of(10).len(), 1);
    s.forget(10, 5, 2);
    assert!(s.of(10).is_empty());
    assert_eq!(s.of(11).len(), 1);
}

/// Settling the waiting slots comes back (on a thread of its own, within
/// 5 s): it waited on itself when the list's lock was held through the
/// loop, and the bake draw stood still (`VICTORY_BAKE_SHOW_NOW=1`).
#[test]
fn settling_the_waiting_slots_does_not_wait_on_itself() {
    const HEAP: usize = 0xba4e;
    let p = Pending {
        handle: 1,
        key: 0,
        list: 0x100,
        submitted: false,
        ahead: false,
        noted: 0,
    };
    for index in 1..=3 {
        let pending = Pending {
            key: u64::from(index),
            ..p
        };
        shows().note(HEAP, index, pending);
    }
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let counts = settle(HEAP, |index, _| match index {
            1 => Fate::Made,
            2 => Fate::LeftList,
            _ => Fate::Gone,
        });
        let _ = tx.send((counts, shows().of(HEAP).len()));
    });
    let back = rx.recv_timeout(std::time::Duration::from_secs(5));
    assert_eq!(back, Ok(([1, 0, 1, 0, 0, 0, 1], 1)), "not back within 5 s");
}

/// A slot left waiting says which of the two ways of [`Pending::safe`] to
/// say no it took: its upload in another list not submitted yet (noted in
/// this frame or an earlier one), or ahead with nothing on its way (here: a
/// record that views no texture).
#[test]
fn a_slot_left_waiting_says_why() {
    let record = [0u32; 8];
    let p = Pending {
        handle: record.as_ptr() as u64,
        key: 2,
        list: 0x100,
        submitted: false,
        ahead: false,
        noted: 7,
    };
    assert_eq!(fate_of(&p, 0x100, 7, false), Fate::Made, "same list");
    assert_eq!(fate_of(&p, 0x200, 7, false), Fate::LeftList);
    assert_eq!(fate_of(&p, 0x200, 8, false), Fate::LeftListOld);
    assert_eq!(fate_of(&p, 0x200, 8, true), Fate::Trusted);
    let submitted = Pending {
        submitted: true,
        ..p
    };
    assert_eq!(fate_of(&submitted, 0x200, 8, true), Fate::Made);
    let ahead = Pending {
        list: 0,
        ahead: true,
        ..p
    };
    assert_eq!(fate_of(&ahead, 0x100, 7, true), Fate::LeftNowhere);
}
