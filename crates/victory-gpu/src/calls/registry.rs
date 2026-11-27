//! The rings of every thread: one set for the title's calls into our
//! modules, one for the work for the card, so that neither pushes the
//! other's calls out. A thread takes a ring of a set at its first note
//! there, and gives its rings back when it ends.

use std::cell::Cell;
use std::sync::atomic::{AtomicU64, Ordering};

use super::ring::Ring;

/// Threads with a ring of a set at once; a thread past them notes nothing there.
pub(super) const RINGS: usize = 256;

/// One set of rings.
pub(super) struct Rings {
    pub(super) all: [Ring; RINGS],
    /// Threads that found no free ring, since the start.
    pub(super) unringed: AtomicU64,
}

impl Rings {
    const fn new() -> Self {
        Rings {
            all: [const { Ring::new() }; RINGS],
            unringed: AtomicU64::new(0),
        }
    }

    /// The ring of thread `id`, if it has one.
    pub(super) fn of(&self, id: u32) -> Option<&Ring> {
        self.all.iter().find(|r| r.owner() == id)
    }
}

/// The sets: the title's calls into our modules, and the card's work.
pub(super) static SETS: [Rings; 2] = [Rings::new(), Rings::new()];
pub(super) const IMPORTS: usize = 0;
pub(super) const DEVICE: usize = 1;

thread_local! {
    static MINE: Cell<[Option<&'static Ring>; 2]> = const { Cell::new([None, None]) };
    static GIVE_BACK: GiveBack = const { GiveBack };
}

/// Frees the thread's rings when the thread ends.
struct GiveBack;

impl Drop for GiveBack {
    fn drop(&mut self) {
        if let Ok(rings) = MINE.try_with(|m| m.replace([None, None])) {
            rings.iter().flatten().for_each(|r| r.release());
        }
    }
}

/// The calling thread's ring of set `set`, claimed on its first note.
pub(super) fn mine(set: usize, id: impl FnOnce() -> u32) -> Option<&'static Ring> {
    MINE.try_with(|m| {
        let mut rings = m.get();
        if rings[set].is_none() {
            rings[set] = keeping_error(|| claim(set, id()));
            m.set(rings);
        }
        rings[set]
    })
    .ok()
    .flatten()
}

/// A free ring of set `set` for thread `id`, given back when the thread ends.
fn claim(set: usize, id: u32) -> Option<&'static Ring> {
    let Some(ring) = SETS[set].all.iter().find(|r| r.claim(id)) else {
        SETS[set].unringed.fetch_add(1, Ordering::Relaxed);
        return None;
    };
    // A thread already ending cannot give the ring back later.
    if GIVE_BACK.try_with(|_| ()).is_err() {
        ring.release();
        return None;
    }
    Some(ring)
}

/// Runs `f` with the thread's last error put back after it: the title's
/// call has not run yet, and a title may look at the error it set before.
fn keeping_error<T>(f: impl FnOnce() -> T) -> T {
    #[cfg(windows)]
    {
        use windows_sys::Win32::Foundation::{GetLastError, SetLastError};
        // SAFETY: plain queries of the calling thread's own value.
        let error = unsafe { GetLastError() };
        let done = f();
        // SAFETY: as above.
        unsafe { SetLastError(error) };
        done
    }
    #[cfg(not(windows))]
    f()
}

/// The calling thread's id, as the system and the reports name it.
pub fn thread_id() -> u32 {
    #[cfg(windows)]
    {
        // SAFETY: a plain query.
        unsafe { windows_sys::Win32::System::Threading::GetCurrentThreadId() }
    }
    #[cfg(not(windows))]
    {
        static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(1);
        thread_local!(static ID: u32 = NEXT.fetch_add(1, Ordering::Relaxed));
        ID.with(|id| *id)
    }
}
