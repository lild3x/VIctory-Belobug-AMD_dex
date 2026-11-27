//! The sets of slots of [`super`]'s late check: those a bake takes, those
//! a list's later bakes add, and those found changed.

use std::collections::{HashSet, VecDeque};

use super::{BEFORE, Noted};

/// Of `recent` (the newest last), the slots noted in `frame` and the
/// [`BEFORE`] frames before it, each once, the newest first, `most` at most.
pub(super) fn pick(recent: &VecDeque<Noted>, frame: u64, most: usize) -> Vec<Noted> {
    let mut seen = HashSet::new();
    let from = frame.saturating_sub(BEFORE);
    let fresh = recent
        .iter()
        .rev()
        .filter(|n| (from..=frame).contains(&n.frame));
    fresh
        .filter(|n| seen.insert((n.heap, n.slot)))
        .take(most)
        .copied()
        .collect()
}

/// `more` added to `into`, those of slots not in it, up to `most` in all.
pub(super) fn merge(into: &mut Vec<Noted>, more: Vec<Noted>, most: usize) {
    let mut seen: HashSet<_> = into.iter().map(|n| (n.heap, n.slot)).collect();
    let room = most.saturating_sub(into.len());
    into.extend(
        more.into_iter()
            .filter(|n| seen.insert((n.heap, n.slot)))
            .take(room),
    );
}

/// Of `slots`, those whose memory's fingerprint (`print`) is not the one
/// noted, looked at within `budget`; and how many were not looked at.
pub(super) fn changed(
    slots: &[Noted],
    print: impl Fn(u64, u64) -> u64,
    budget: std::time::Duration,
) -> (Vec<Noted>, u64) {
    let began = std::time::Instant::now();
    let mut changed = Vec::new();
    for (i, n) in slots.iter().enumerate() {
        if began.elapsed() > budget {
            return (changed, (slots.len() - i) as u64);
        }
        if print(n.at, n.len) != n.print {
            changed.push(*n);
        }
    }
    (changed, 0)
}
