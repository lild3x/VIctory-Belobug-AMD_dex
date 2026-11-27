//! One thread's last calls, kept without locks or the heap: a note is five
//! relaxed stores (plain moves on x86) and the count's store, and a crash
//! report reads them from any thread.
//!
//! A reader may meet a call half written by its thread: reports take what
//! they find, as the thread that wrote it has usually stopped.

use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};

/// Calls a ring keeps.
pub const ENTRIES: usize = 64;

/// One call as kept.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Call {
    /// When, in the processor's time-stamp ticks ([`super::clock`]).
    pub at: u64,
    /// What was called (the kinds `calls` names).
    pub what: u32,
    /// What it gave back (an HRESULT, or 0).
    pub result: u32,
    /// Its essential arguments.
    pub args: [u64; 3],
}

#[derive(Default)]
struct Slot {
    at: AtomicU64,
    what: AtomicU64,
    args: [AtomicU64; 3],
}

impl Slot {
    const fn new() -> Self {
        Slot {
            at: AtomicU64::new(0),
            what: AtomicU64::new(0),
            args: [const { AtomicU64::new(0) }; 3],
        }
    }
}

/// One thread's ring.
pub struct Ring {
    /// The thread that writes it (0: none).
    owner: AtomicU32,
    /// Calls written since it was claimed.
    written: AtomicU64,
    slots: [Slot; ENTRIES],
}

impl Default for Ring {
    fn default() -> Self {
        Self::new()
    }
}

impl Ring {
    /// An unclaimed ring.
    pub const fn new() -> Self {
        Ring {
            owner: AtomicU32::new(0),
            written: AtomicU64::new(0),
            slots: [const { Slot::new() }; ENTRIES],
        }
    }

    /// The thread that writes it, 0 for none.
    pub fn owner(&self) -> u32 {
        self.owner.load(Ordering::Acquire)
    }

    /// Takes the ring for thread `id` (not 0) if nobody has it: whether it did.
    pub fn claim(&self, id: u32) -> bool {
        let taken = self
            .owner
            .compare_exchange(0, id, Ordering::AcqRel, Ordering::Relaxed)
            .is_ok();
        if taken {
            self.written.store(0, Ordering::Release);
        }
        taken
    }

    /// Gives the ring up (its thread ends).
    pub fn release(&self) {
        self.owner.store(0, Ordering::Release);
    }

    /// Keeps `call`, over the oldest when the ring is full. Only the owner writes.
    pub fn push(&self, call: Call) {
        let n = self.written.load(Ordering::Relaxed);
        let slot = &self.slots[(n % ENTRIES as u64) as usize];
        slot.at.store(call.at, Ordering::Relaxed);
        slot.what.store(
            u64::from(call.what) | u64::from(call.result) << 32,
            Ordering::Relaxed,
        );
        for (to, from) in slot.args.iter().zip(call.args) {
            to.store(from, Ordering::Relaxed);
        }
        self.written.store(n + 1, Ordering::Release);
    }

    /// The calls kept, oldest first, into `out`: how many.
    pub fn read(&self, out: &mut [Call; ENTRIES]) -> usize {
        let n = self.written.load(Ordering::Acquire);
        let kept = n.min(ENTRIES as u64);
        for (i, to) in (n - kept..n).zip(out.iter_mut()) {
            let slot = &self.slots[(i % ENTRIES as u64) as usize];
            let what = slot.what.load(Ordering::Relaxed);
            *to = Call {
                at: slot.at.load(Ordering::Relaxed),
                what: what as u32,
                result: (what >> 32) as u32,
                args: [0, 1, 2].map(|a| slot.args[a].load(Ordering::Relaxed)),
            };
        }
        kept as usize
    }

    /// When the newest call kept was made.
    pub fn newest(&self) -> Option<u64> {
        let n = self.written.load(Ordering::Acquire);
        let slot = &self.slots[(n.checked_sub(1)? % ENTRIES as u64) as usize];
        Some(slot.at.load(Ordering::Relaxed))
    }
}

#[cfg(test)]
#[path = "ring_tests.rs"]
mod tests;
