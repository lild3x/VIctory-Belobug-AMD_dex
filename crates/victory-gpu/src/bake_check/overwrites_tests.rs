use super::*;

/// A copy is found by its texture and its memory, and is submitted
/// only by its own list's submission.
#[test]
fn a_copy_is_submitted_by_its_own_list() {
    let mut c = Copies::default();
    c.copied(
        7,
        0x1000,
        Wrote {
            list: 1,
            frame: 5,
            submitted: false,
            live: 3,
        },
    );
    c.submitted(7, 2, 5);
    c.submitted(7, 1, 4);
    assert_eq!(c.of(7).map(|c| c.submitted), Some(false));
    c.submitted(7, 1, 5);
    assert_eq!(c.of(7).map(|c| c.submitted), Some(true));
    assert_eq!(c.at(0x1000), Some(7));
    assert_eq!(c.at(0x2000), None);
}

/// Lines: the first 200, then one in 1000.
#[test]
fn lines_thin_out_after_200() {
    assert!(said(1) && said(200) && !said(201) && said(1000) && !said(1001));
}
