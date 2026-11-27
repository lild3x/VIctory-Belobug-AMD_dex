//! What becomes of the slots that wait to be shown, before a bake draw
//! ([`super::HostHeap::bake_show_now`]), and why one is left waiting.

use super::{Pending, shows};
use crate::texture::ahead;

/// What becomes of a waiting slot, in the order of the counts of
/// [`super::HostHeap::bake_show_now`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Fate {
    Made,
    /// Made: its upload is in another list, not submitted yet, trusted to
    /// run before the draw (`VICTORY_BAKE_SHOW_NOW=2`).
    Trusted,
    /// Left: its upload is in another list, not submitted yet, noted in
    /// this frame or (`LeftListOld`) in an earlier one.
    LeftList,
    LeftListOld,
    /// Left: its upload ahead is on its way on the copy queue.
    LeftAhead,
    /// Left: shown after an upload ahead, but for its texture's host copy
    /// none is on its way or has run (no host copy, or one whose upload
    /// went into a list or was never asked for).
    LeftNowhere,
    Gone,
}

impl Fate {
    /// Whether the slot goes on waiting.
    pub(super) fn left(self) -> bool {
        matches!(
            self,
            Fate::LeftList | Fate::LeftListOld | Fate::LeftAhead | Fate::LeftNowhere
        )
    }
}

/// Each slot of heap `heap` that waits to be shown goes where `decide`
/// says, and is forgotten unless left; returns how many went each way.
/// Listed before the loop: the forgetting takes the list's lock.
pub(super) fn settle(heap: usize, decide: impl Fn(u32, Pending) -> Fate) -> [u64; 7] {
    let mut counts = [0u64; 7];
    let waiting = shows().of(heap);
    for (index, p) in waiting {
        let fate = decide(index, p);
        if !fate.left() {
            shows().forget(heap, index, p.key);
        }
        counts[fate as usize] += 1;
    }
    counts
}

/// What becomes of slot `p`, gone aside, for a draw recorded into the list
/// at `at` in `frame`: made; made trusting another list (`trust`, see
/// [`Pending::safe`]); or left, by which of the two ways `safe` has to say
/// no, and for an upload ahead whether one is on its way.
pub(super) fn fate_of(p: &Pending, at: usize, frame: u64, trust: bool) -> Fate {
    let state = if p.ahead { ahead_state(p.handle) } else { None };
    let landed = state == Some(ahead::DONE);
    if p.safe(at, landed, false) {
        return Fate::Made;
    }
    if p.safe(at, landed, trust) {
        return Fate::Trusted;
    }
    match state {
        _ if !p.ahead && p.noted < frame => Fate::LeftListOld,
        _ if !p.ahead => Fate::LeftList,
        Some(ahead::PENDING) => Fate::LeftAhead,
        _ => Fate::LeftNowhere,
    }
}

/// The state of the upload ahead of the host copy of the texture the
/// record at `handle` views (`crate::texture::ahead`); `None`: no host
/// copy of a texture.
fn ahead_state(handle: u64) -> Option<u8> {
    use crate::descriptor::View;
    use std::sync::atomic::Ordering::Relaxed;
    let view = crate::descriptor::view(handle);
    match view
        .as_ref()
        .and_then(crate::descriptor::host::placed_texture)
        .or(view)
    {
        Some(View::Shader(resource, _)) => {
            crate::resource::made_copy(resource as crate::object::This)
                .map(|copy| copy.ahead.load(Relaxed))
        }
        _ => None,
    }
}
