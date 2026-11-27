use super::book::{Book, Marks, Verdict};
use super::{Mode, mode_of};

const T: usize = 0x10;
const H: usize = 0x20;
const K: usize = 7;

fn late(back: Option<(u32, Marks)>, covered: bool) -> Verdict<u32> {
    Verdict::Late { back, covered }
}

fn marks(whole: u64, each: &[(u32, u64)]) -> Marks {
    let mut m = Marks::default();
    if whole != 0 {
        m.mark(None, whole);
    }
    for &(sub, at) in each {
        m.mark(Some(sub), at);
    }
    m
}

/// The switch: on unless 0; `count` only counts (with diagnostics; off
/// without).
#[test]
fn the_switch_is_on_unless_0_or_count() {
    for on in [None, Some("1"), Some(""), Some("2"), Some("yes")] {
        assert_eq!(mode_of(on), Mode::Restore, "{on:?}");
    }
    assert_eq!(mode_of(Some("0")), Mode::Off);
    assert_eq!(mode_of(Some(" 0 ")), Mode::Off);
    let count = if cfg!(feature = "diagnostics") { Mode::Count } else { Mode::Off };
    assert_eq!(mode_of(Some("count")), count);
}

/// An upload that reaches the queue before any copy into its texture is in
/// time: the copies run after it, armed or not.
#[test]
fn an_upload_ahead_of_every_copy_is_in_time() {
    let mut b = Book::<u32>::default();
    assert_eq!(b.upload_ran(T, H), Verdict::InTime);
    b.arm(T, H, Some((K, 1)));
    assert_eq!(b.upload_ran(T, H), Verdict::InTime);
}

/// Behind a copy on the queue, an upload into the same host copy is late;
/// without a keep nothing puts the copy back.
#[test]
fn an_upload_behind_a_copy_is_late() {
    let mut b = Book::<u32>::default();
    b.copy_ran(T, H, Some(0), None);
    assert_eq!(b.upload_ran(T, H), late(None, false));
}

/// Armed, the first copy's snapshot of the whole texture and the later
/// copies' of their subresource put back everything the copies wrote.
#[test]
fn snapshots_on_the_queue_put_everything_back() {
    let mut b = Book::<u32>::default();
    b.arm(T, H, Some((K, 1)));
    b.copy_ran(T, H, Some(3), Some((K, None)));
    b.copy_ran(T, H, Some(4), Some((K, Some(4))));
    assert_eq!(b.upload_ran(T, H), late(Some((1, marks(1, &[(4, 2)]))), true));
}

/// A copy whose snapshot is not on the queue leaves the keep behind what
/// the copies wrote: put back, not covered.
#[test]
fn a_copy_without_its_snapshot_is_not_covered() {
    let mut b = Book::<u32>::default();
    b.arm(T, H, Some((K, 1)));
    b.copy_ran(T, H, Some(0), Some((K, None)));
    b.copy_ran(T, H, Some(1), None);
    assert_eq!(b.upload_ran(T, H), late(Some((1, marks(1, &[]))), false));
}

/// Only snapshots on the queue count, and only into the texture's keep: one
/// into another keep (an earlier one) puts nothing back.
#[test]
fn only_snapshots_into_its_keep_on_the_queue_count() {
    let mut b = Book::<u32>::default();
    b.arm(T, H, Some((K, 1)));
    b.copy_ran(T, H, Some(2), Some((K + 1, None)));
    assert_eq!(b.upload_ran(T, H), late(None, false));
}

/// Subresources snapshotted one by one are put back one by one; one the
/// copies wrote and no snapshot holds is not covered.
#[test]
fn subresources_are_put_back_one_by_one() {
    let mut b = Book::<u32>::default();
    b.arm(T, H, Some((K, 1)));
    b.copy_ran(T, H, Some(5), Some((K, Some(5))));
    assert_eq!(b.upload_ran(T, H), late(Some((1, marks(0, &[(5, 1)]))), true));
    b.copy_ran(T, H, Some(6), None);
    let Verdict::Late { back: Some((_, kept)), covered } = b.upload_ran(T, H) else {
        panic!("not late");
    };
    assert_eq!(kept.parts(), (false, vec![5]));
    assert!(!covered);
}

/// An upload into another host copy than the copies wrote is not theirs.
#[test]
fn an_upload_into_another_host_copy_is_told_apart() {
    let mut b = Book::<u32>::default();
    b.copy_ran(T, H, Some(0), None);
    assert_eq!(b.upload_ran(T, H + 1), Verdict::OtherCopy);
}

/// Arming twice keeps the first keep, and only for its host copy.
#[test]
fn arming_twice_keeps_the_first_keep() {
    let mut b = Book::<u32>::default();
    assert_eq!(b.arm(T, H, Some((K, 1))), (true, Some(1)));
    assert_eq!(b.arm(T, H, Some((K + 1, 2))), (false, Some(1)));
    assert_eq!(b.armed(T, H), Some(Some(1)));
    assert_eq!(b.armed(T, H + 1), None);
    assert_eq!(b.armed(T + 1, H), None);
}

/// Unarmed, a texture has no keep; armed again, its new keep holds nothing
/// until its own snapshot is on the queue.
#[test]
fn a_texture_armed_again_starts_with_an_empty_keep() {
    let mut b = Book::<u32>::default();
    b.arm(T, H, Some((K, 1)));
    b.copy_ran(T, H, Some(0), Some((K, None)));
    assert!(b.disarm(T));
    assert!(!b.disarm(T));
    assert_eq!(b.armed(T, H), None);
    assert_eq!(b.upload_ran(T, H), late(None, false));
    assert_eq!(b.arm(T, H, Some((K + 1, 2))), (true, Some(2)));
    assert_eq!(b.upload_ran(T, H), late(None, false));
    b.copy_ran(T, H, Some(1), Some((K + 1, None)));
    assert_eq!(b.upload_ran(T, H), late(Some((2, marks(2, &[]))), true));
}

/// A copy into a new host copy of the texture starts it over.
#[test]
fn a_new_host_copy_starts_over() {
    let mut b = Book::<u32>::default();
    b.arm(T, H, Some((K, 1)));
    b.copy_ran(T, H, Some(0), Some((K, None)));
    b.copy_ran(T, H + 1, Some(0), None);
    assert_eq!(b.armed(T, H), None);
    assert_eq!(b.upload_ran(T, H + 1), late(None, false));
    assert_eq!(b.upload_ran(T, H), Verdict::OtherCopy);
}

/// A texture the title released is forgotten.
#[test]
fn a_released_texture_is_forgotten() {
    let mut b = Book::<u32>::default();
    b.copy_ran(T, H, Some(0), None);
    b.forget(T);
    assert_eq!(b.upload_ran(T, H), Verdict::InTime);
}

/// Marks cover the writes they are at or after; a write of the whole
/// texture asks for a mark of the whole.
#[test]
fn marks_cover_the_writes_they_follow() {
    let mut keep = marks(4, &[]);
    assert!(keep.covers(&marks(0, &[(1, 4)])));
    assert!(!keep.covers(&marks(0, &[(1, 5)])));
    keep.mark(Some(1), 5);
    assert!(keep.covers(&marks(0, &[(1, 5), (2, 3)])));
    assert!(!keep.covers(&marks(6, &[])));
    assert!(!marks(0, &[(1, 9), (2, 9)]).covers(&marks(6, &[])));
    keep.mark(None, 6);
    assert!(keep.covers(&marks(6, &[(1, 5)])));
    assert!(Marks::default().covers(&Marks::default()));
    assert!(!Marks::default().any());
}
