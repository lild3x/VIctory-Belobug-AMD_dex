//! What the switches and the check of the title's bake (`crate::bake`) ask
//! of the queue of texture slots and of the heap: every slot that still has
//! a fingerprint whatever its due frame, the slots whose looks are over
//! (their fingerprint kept only for those switches), and the slots that wait
//! to be shown after their upload ([`super::show_after`]).

use std::collections::BTreeMap;
use std::sync::Mutex;

use super::{HostHeap, TextureQueue, record_key};
use crate::host::HostList;
use left::{Fate, fate_of, settle};

#[path = "bake_left.rs"]
mod left;

impl TextureQueue {
    /// Every slot uploaded whole and waiting for another look, whatever
    /// its due frame, with its write.
    pub(super) fn fingerprinted(&self) -> Vec<(u32, u64)> {
        self.slots.iter().filter(|(_, w)| w.checked.2 != 0).map(|(&i, w)| (i, w.write)).collect()
    }

    /// The frame slot `index` is due from, if it is in the queue.
    pub(super) fn due_of(&self, index: u32) -> Option<u64> {
        self.slots.get(&index).map(|w| w.due)
    }

    /// Slot `index`'s looks are over: where its memory is and its
    /// fingerprint are kept, unless it is in the queue again.
    pub(super) fn finished(&mut self, index: u32, at: (u64, u64), print: u64) {
        if !self.slots.contains_key(&index) {
            self.finished.insert(index, (at.0, at.1, print));
        }
    }

    /// Every slot with a fingerprint, in the queue or finished: slot,
    /// address, bytes, fingerprint, and whether it is finished.
    pub(super) fn prints(&self) -> Vec<(u32, u64, u64, u64, bool)> {
        let queued = self.slots.iter().filter(|(_, w)| w.checked.2 != 0);
        let queued = queued.map(|(&i, w)| (i, w.checked.0, w.checked.1, w.checked.2, false));
        queued.chain(self.finished.iter().map(|(&i, &(at, len, print))| (i, at, len, print, true))).collect()
    }

    /// The finished slots of `changed` are written again at `frame`, due
    /// at once; returns them with their writes.
    pub(super) fn finished_changed(&mut self, frame: u64, changed: &[u32]) -> Vec<(u32, u64)> {
        let mut back = Vec::new();
        let finished: Vec<u32> = changed.iter().copied().filter(|i| self.finished.contains_key(i)).collect();
        for index in finished {
            self.changed(index, frame, frame);
            back.extend(self.slots.get(&index).map(|w| (index, w.write)));
        }
        back
    }
}

/// A slot that shows its texture only once its upload has run: the record
/// it is to be made from (its handle and key), the list that holds the
/// upload (its address) and whether that list was submitted, or whether
/// the upload is on the copy queue (`crate::texture::ahead`); and the
/// frame it was noted in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Pending {
    handle: u64,
    key: u64,
    list: usize,
    submitted: bool,
    ahead: bool,
    noted: u64,
}

impl Pending {
    /// Whether a draw recorded into the list at `list` reads the upload's
    /// texels if the slot shows the texture now: the upload is earlier in
    /// that list, or in one submitted before it, or ahead and `landed`; or,
    /// `trusted` (`VICTORY_BAKE_SHOW_NOW=2`), in any list, as the pass before
    /// a bake trusts an upload in a list before (`crate::draw`).
    fn safe(&self, list: usize, landed: bool, trusted: bool) -> bool {
        if self.ahead { landed } else { self.submitted || self.list == list || trusted }
    }
}

/// The pending slots, by heap (its address) and slot.
#[derive(Default)]
pub(super) struct Shows(BTreeMap<(usize, u32), Pending>);

impl Shows {
    fn note(&mut self, heap: usize, index: u32, pending: Pending) {
        self.0.insert((heap, index), pending);
    }

    fn submitted(&mut self, heap: usize, index: u32, key: u64) {
        if let Some(p) = self.0.get_mut(&(heap, index)).filter(|p| p.key == key) {
            p.submitted = true;
        }
    }

    fn forget(&mut self, heap: usize, index: u32, key: u64) {
        if self.0.get(&(heap, index)).is_some_and(|p| p.key == key) {
            self.0.remove(&(heap, index));
        }
    }

    fn of(&self, heap: usize) -> Vec<(u32, Pending)> {
        self.0.range((heap, 0)..=(heap, u32::MAX)).map(|(&(_, i), &p)| (i, p)).collect()
    }
}

static SHOWS: Mutex<Shows> = Mutex::new(Shows(BTreeMap::new()));

fn shows() -> std::sync::MutexGuard<'static, Shows> {
    SHOWS.lock().unwrap_or_else(|e| e.into_inner())
}

impl HostHeap {
    fn own(&self) -> usize {
        std::ptr::from_ref(self) as usize
    }

    /// Slot `index` shows the record at `handle` once its upload, recorded
    /// into `list` (or ahead, `list` none), has run.
    pub(super) fn shows_note(&self, list: Option<&HostList>, index: u32, handle: u64) {
        let (heap, key) = (self.own(), record_key(handle));
        let at = list.map_or(0, |l| std::ptr::from_ref(l) as usize);
        let (ahead, noted) = (list.is_none(), crate::frame::current());
        let pending = Pending { handle, key, list: at, submitted: false, ahead, noted };
        shows().note(heap, index, pending);
        if let Some(list) = list {
            list.defer_host(move || shows().submitted(heap, index, key));
        }
    }

    /// Slot `index` was made from the record `key`, or will not be.
    pub(super) fn shows_forget(&self, index: u32, key: u64) {
        shows().forget(self.own(), index, key);
    }

    /// How many slots of this heap wait to be shown.
    pub(crate) fn shows_waiting(&self) -> usize {
        shows().of(self.own()).len()
    }

    /// Before a bake draw recorded into `list`: the waiting slots whose
    /// upload runs before it are made now. Waits for the uploads ahead (a
    /// second at most). Returns how many were made, left waiting (by why)
    /// and no longer waiting (made meanwhile or written again), in the order
    /// of `left::Fate`, and the microseconds that wait took. `trust`:
    /// `VICTORY_BAKE_SHOW_NOW=2` ([`Pending::safe`]).
    pub(crate) fn bake_show_now(&self, list: &HostList, trust: bool) -> ([u64; 7], u64) {
        let waiting = shows().of(self.own());
        if waiting.is_empty() {
            return ([0; 7], 0);
        }
        let began = std::time::Instant::now();
        if waiting.iter().any(|(_, p)| p.ahead) {
            crate::texture::ahead::wait_landed(1000);
        }
        let waited = began.elapsed().as_micros() as u64;
        self.texture_slots_flip();
        let (at, frame) = (std::ptr::from_ref(list) as usize, crate::frame::current());
        let counts = settle(self.own(), |index, p| {
            if record_key(p.handle) != p.key || self.made.get(index) == Some(p.key) {
                return Fate::Gone;
            }
            let fate = fate_of(&p, at, frame, trust);
            if !fate.left() {
                let _ = self.mirror(index, p.handle, true);
            }
            fate
        });
        (counts, waited)
    }
}

#[cfg(test)]
#[path = "bake_tests.rs"]
mod tests;
