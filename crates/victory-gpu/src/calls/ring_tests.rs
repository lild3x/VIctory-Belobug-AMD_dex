use super::*;

fn call(at: u64, what: u32) -> Call {
    Call {
        at,
        what,
        result: 0,
        args: [at, 2, 3],
    }
}

fn kept(ring: &Ring) -> Vec<Call> {
    let mut out = [Call::default(); ENTRIES];
    let n = ring.read(&mut out);
    out[..n].to_vec()
}

#[test]
fn a_ring_keeps_its_calls_oldest_first() {
    let ring = Ring::new();
    assert!(ring.claim(7));
    ring.push(call(10, 1));
    ring.push(call(20, 2));
    assert_eq!(kept(&ring), [call(10, 1), call(20, 2)]);
}

#[test]
fn a_full_ring_keeps_the_newest() {
    let ring = Ring::new();
    assert!(ring.claim(7));
    for i in 0..(ENTRIES as u64 + 5) {
        ring.push(call(i, 1));
    }
    let calls = kept(&ring);
    assert_eq!(calls.len(), ENTRIES);
    assert_eq!(calls[0].at, 5);
    assert_eq!(calls[ENTRIES - 1].at, ENTRIES as u64 + 4);
}

#[test]
fn a_claimed_ring_is_not_claimed_again_until_released() {
    let ring = Ring::new();
    assert_eq!(ring.owner(), 0);
    assert!(ring.claim(7));
    assert!(!ring.claim(8));
    assert_eq!(ring.owner(), 7);
    ring.push(call(1, 1));
    ring.release();
    assert!(ring.claim(8));
    assert!(kept(&ring).is_empty(), "a new owner starts with no calls");
}

#[test]
fn the_result_and_arguments_are_kept() {
    let ring = Ring::new();
    assert!(ring.claim(1));
    let c = Call {
        at: 5,
        what: 3,
        result: 0x8007_000E,
        args: [u64::MAX, 0, 42],
    };
    ring.push(c);
    assert_eq!(kept(&ring), [c]);
}

#[test]
fn the_newest_call_is_said() {
    let ring = Ring::new();
    assert!(ring.claim(1));
    assert_eq!(ring.newest(), None);
    ring.push(call(5, 1));
    ring.push(call(9, 1));
    assert_eq!(ring.newest(), Some(9));
}
