use super::{AFTER, Due, due};

/// The look at the run comes once the copy's list has run, the line
/// `AFTER` frames after the replacement once that look is made, or when
/// the watch has waited too long.
#[test]
fn a_watch_looks_when_its_list_has_run_then_says_its_line() {
    let f = 100;
    assert_eq!(due(u64::MAX, 50, false, f, f + 20, false), Due::Wait);
    assert_eq!(due(7, 6, false, f, f + 20, false), Due::Wait);
    assert_eq!(due(7, 7, false, f, f + 1, false), Due::Ran);
    assert_eq!(due(7, 7, true, f, f + AFTER - 1, false), Due::Wait);
    assert_eq!(due(7, 7, true, f, f + AFTER, false), Due::Line);
    assert_eq!(due(u64::MAX, 50, false, f, f + 900, true), Due::Line);
    assert_eq!(due(7, 9, false, f, f + 900, true), Due::Ran);
}
