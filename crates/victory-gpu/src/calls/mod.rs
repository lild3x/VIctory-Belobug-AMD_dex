//! The layer's last calls, per thread, for the reports of a crash, a lost
//! card or a hang: the title's calls into our modules (with
//! `VICTORY_CALLS_TITLE=1` each import bound to us goes through the
//! loader's stub, `victory_loader::traced`), its presents, the submissions
//! to the card, and what the title has the device create, with what it
//! gave back.
//!
//! A note is a thread-local read, the time-stamp counter and six stores in
//! the thread's own ring ([`ring`]); names and text are made only for a
//! report. `VICTORY_CRASH_LOG=0` turns notes off.

pub mod clock;
mod registry;
mod ring;
mod show;

use std::fmt::{self, Write};
use std::sync::OnceLock;
use std::sync::atomic::Ordering;

pub use registry::thread_id;
use registry::{DEVICE, IMPORTS, RINGS, SETS, mine};
pub use ring::{Call, ENTRIES};
pub use show::Names;

/// Calls listed of a thread that is not the one reported, and threads listed.
const OTHERS_CALLS: usize = 8;
const OTHERS: usize = 48;

/// What a call was.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum What {
    /// The title presented a frame: frame, planes.
    Present = 1,
    /// Lists go to the card: lists, parts, sent ahead.
    Submit,
    /// They ran: lists, microseconds on the card.
    Submitted,
    /// The title made a committed resource: bytes, format, dimension.
    Committed,
    /// A placed one: bytes, format, offset in its heap.
    Placed,
    /// A heap: bytes, flags.
    Heap,
    /// A resource at an address of the title's: bytes, format, address.
    AtAddress,
    /// A pipeline state: kind (0 graphics, 1 compute, 2 stream), object.
    Pipeline,
    /// The layer found the host device removed.
    DeviceLost,
    /// The title ended itself: code.
    TitleExit,
    /// The title called one of our modules' functions (its number in the
    /// loader's table as the result): its first three arguments.
    Import,
}

impl What {
    /// The last kind, as a number.
    pub const LAST: u32 = What::Import as u32;
}

/// Whether notes are kept (`VICTORY_CRASH_LOG` is not `0`).
pub fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var("VICTORY_CRASH_LOG").map_or(true, |v| v.trim() != "0"))
}

/// Microseconds since the notes' clock started ([`clock::start`]).
pub fn now_us() -> u64 {
    clock::now_us()
}

/// Keeps a call of the calling thread's (the card's work).
pub fn note(what: What, result: u32, args: [u64; 3]) {
    if on()
        && let Some(ring) = mine(DEVICE, thread_id)
    {
        ring.push(Call {
            at: clock::ticks(),
            what: what as u32,
            result,
            args,
        });
    }
}

/// Keeps a call of the title's into our modules: the loader's stubs call
/// this with the import's number and the call's first three arguments.
pub extern "system" fn note_import(index: u32, a: u64, b: u64, c: u64) {
    if let Some(ring) = mine(IMPORTS, thread_id) {
        ring.push(Call {
            at: clock::ticks(),
            what: What::Import as u32,
            result: index,
            args: [a, b, c],
        });
    }
}

/// Writes the threads' last calls, both sets merged in time: `culprit`'s
/// first and all of them, then the threads that called last, a few each
/// (with `full`, all of theirs too: a lost card or a hang, where the
/// thread that reports is not the one that matters). No allocation.
pub fn write(out: &mut dyn Write, culprit: u32, full: bool, names: Names<'_>) -> fmt::Result {
    let view = show::View {
        now_us: now_us(),
        names,
    };
    let mut order = [(0u64, 0u32); RINGS * 2];
    let mut found = 0;
    for ring in SETS.iter().flat_map(|s| s.all.iter()) {
        let (id, Some(at)) = (ring.owner(), ring.newest()) else {
            continue;
        };
        match order[..found].iter_mut().find(|(_, t)| *t == id) {
            Some(seen) => seen.0 = seen.0.max(at),
            None if id != 0 => {
                order[found] = (at, id);
                found += 1;
            }
            None => {}
        }
    }
    order[..found].sort_unstable_by(|a, b| b.cmp(a));
    thread(out, culprit, 2 * ENTRIES, true, &view)?;
    let most = if full { 2 * ENTRIES } else { OTHERS_CALLS };
    for &(_, id) in order[..found]
        .iter()
        .filter(|(_, id)| *id != culprit)
        .take(OTHERS)
    {
        thread(out, id, most, false, &view)?;
    }
    let unringed: u64 = SETS
        .iter()
        .map(|s| s.unringed.load(Ordering::Relaxed))
        .sum();
    if found > OTHERS + 1 || unringed > 0 {
        writeln!(
            out,
            "({found} threads have notes; {unringed} times a thread found no ring)"
        )?;
    }
    Ok(())
}

/// One thread's calls of both sets, merged in time: its last `most`.
fn thread(
    out: &mut dyn Write,
    id: u32,
    most: usize,
    culprit: bool,
    view: &show::View<'_>,
) -> fmt::Result {
    let mut calls = [[Call::default(); ENTRIES]; 2];
    let mut n = [0; 2];
    for set in [IMPORTS, DEVICE] {
        n[set] = SETS[set].of(id).map_or(0, |r| r.read(&mut calls[set]));
    }
    if n == [0, 0] && !culprit {
        return Ok(());
    }
    let total = n[0] + n[1];
    let shown = total.min(most);
    let mark = if culprit { " (the one reported)" } else { "" };
    writeln!(
        out,
        "thread {id}{mark}: {shown} of its last {total} calls, newest last"
    )?;
    let (mut i, mut j) = (0, 0);
    for k in 0..total {
        let first = j >= n[1] || (i < n[0] && calls[0][i].at <= calls[1][j].at);
        let call = if first { &calls[0][i] } else { &calls[1][j] };
        if first {
            i += 1
        } else {
            j += 1
        }
        if k >= total - shown {
            show::call(out, call, view)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
