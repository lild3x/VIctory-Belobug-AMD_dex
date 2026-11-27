//! The heap's side of the looks the bake's switches and check take at
//! texture memory ([`super::bake`], `crate::bake`).

use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

use super::HostHeap;

impl HostHeap {
    fn queue(&self) -> std::sync::MutexGuard<'_, super::TextureQueue> {
        self.textures.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// See [`super::TextureQueue::fingerprinted`].
    pub(crate) fn texture_slots_fingerprinted(&self) -> Vec<(u32, u64)> {
        self.queue().fingerprinted()
    }

    /// See [`super::TextureQueue::due_of`].
    pub(crate) fn texture_slot_due(&self, index: u32) -> Option<u64> {
        self.queue().due_of(index)
    }

    /// See [`super::TextureQueue::finished`].
    pub(crate) fn texture_slot_finished(&self, index: u32, at: (u64, u64), print: u64) {
        self.queue().finished(index, at, print);
    }

    /// The finished slots whose memory no longer has their fingerprint are
    /// due at once ([`super::TextureQueue::finished_changed`]): returns the
    /// slots looked at, and those found changed with their writes.
    pub(crate) fn texture_slots_relook(&self, frame: u64) -> (u64, Vec<(u32, u64)>) {
        let finished: Vec<_> = self.queue().prints().into_iter().filter(|p| p.4).collect();
        let changed: Vec<u32> = finished
            .iter()
            .filter(|&&(_, at, len, print, _)| crate::texture::fingerprint(at, len) != print)
            .map(|p| p.0)
            .collect();
        let back = if changed.is_empty() {
            Vec::new()
        } else {
            self.queue().finished_changed(frame, &changed)
        };
        (finished.len() as u64, back)
    }

    /// For the bake check: of the slots with a fingerprint (in the queue
    /// and finished), within `budget`, those whose memory no longer has it:
    /// what the card shows of them is not what title memory holds. Returns
    /// [looked at, changed in the queue, changed finished, not looked at].
    /// Each call starts where the last one stopped.
    pub(crate) fn texture_slots_stale(&self, budget: std::time::Duration) -> [u64; 4] {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let prints = self.queue().prints();
        let began = std::time::Instant::now();
        let mut counts = [0u64; 4];
        let start = NEXT.load(Relaxed) % prints.len().max(1);
        for (n, &(_, at, len, print, finished)) in prints
            .iter()
            .cycle()
            .skip(start)
            .take(prints.len())
            .enumerate()
        {
            if began.elapsed() > budget {
                counts[3] = (prints.len() - n) as u64;
                NEXT.store(start + n, Relaxed);
                break;
            }
            counts[0] += 1;
            if crate::texture::fingerprint(at, len) != print {
                counts[if finished { 2 } else { 1 }] += 1;
            }
        }
        counts
    }
}
