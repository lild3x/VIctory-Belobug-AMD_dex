//! The late check of the title's bake (`VICTORY_BAKE_CHECK=2`, or `3` with
//! the sources' check; a build with diagnostics, off): whether the title
//! memory of the textures a bake draw may pick changes after the draw was
//! recorded. The texture pass decides at the recording whether a slot needs
//! an upload (the fingerprint of its memory, `crate::texture::unchanged`);
//! an upload it records into the list takes the bytes at the list's
//! submission, one ahead on the copy queue when that runs, a slot found in
//! place none. The slots the pass looked at in a bake draw's frame and the
//! two before ([`in_place`], [`uploaded`]) are looked at again when the
//! draw's list is submitted, and 2, 8 and 30 frames later (`looks`).
//!
//! Blind spots: the fingerprint reads three 16 KiB windows of a texture
//! larger than 48 KiB; partly mapped uploads, and slots whose looks were
//! over or not due, are not noted.

#[path = "late_looks.rs"]
mod looks;
#[path = "late_sets.rs"]
mod sets;

use std::collections::VecDeque;
use std::sync::Mutex;

use crate::descriptor::host::HostHeap;
use crate::host::HostList;
use sets::{changed, merge, pick};

/// How a slot the pass looked at has its bytes on the card.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Got {
    /// Found unchanged: no upload.
    InPlace,
    /// An upload recorded into the list.
    Listed,
    /// An upload ahead, on the copy queue (`crate::texture::ahead`).
    Ahead,
}

/// A slot the pass looked at: heap and index, memory, the fingerprint the
/// pass took, how it has its bytes, whether in the pass before a bake, and
/// the frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Noted {
    heap: usize,
    slot: u32,
    at: u64,
    len: u64,
    print: u64,
    got: Got,
    baking: bool,
    frame: u64,
}

/// Slots noted at most, the newest last.
const KEPT: usize = 1 << 15;
/// Slots looked at again for one frame's bakes at most, the newest first.
const MOST: usize = 1024;
/// Frames before a bake's whose slots are taken too.
const BEFORE: u64 = 2;

static RECENT: Mutex<VecDeque<Noted>> = Mutex::new(VecDeque::new());
/// The lists with bake draws not submitted yet, by list and frame, with
/// the slots they are to look at.
static LISTS: Mutex<Vec<((usize, u64), Vec<Noted>)>> = Mutex::new(Vec::new());

/// The pass found slot `slot` of `host` in place, its memory at `span`
/// with fingerprint `print` (`baking`: the pass before a bake).
pub(crate) fn in_place(host: &HostHeap, slot: u32, span: (u64, u64), print: u64, baking: bool) {
    note(host, slot, span, print, Got::InPlace, baking);
}

/// The pass uploaded slot `slot` of `host`, into the list or `ahead`.
pub(crate) fn uploaded(
    host: &HostHeap,
    slot: u32,
    span: (u64, u64),
    print: u64,
    ahead: bool,
    baking: bool,
) {
    let got = if ahead { Got::Ahead } else { Got::Listed };
    note(host, slot, span, print, got, baking);
}

fn note(host: &HostHeap, slot: u32, (at, len): (u64, u64), print: u64, got: Got, baking: bool) {
    if !crate::bake::late_check() {
        return;
    }
    let heap = std::ptr::from_ref(host) as usize;
    let frame = crate::frame::current();
    let noted = Noted {
        heap,
        slot,
        at,
        len,
        print,
        got,
        baking,
        frame,
    };
    let mut recent = RECENT.lock().unwrap_or_else(|e| e.into_inner());
    if recent.len() >= KEPT {
        recent.pop_front();
    }
    recent.push_back(noted);
}

/// A bake draw is recorded into `list`: the slots noted in its frame and
/// the two before are looked at again when `list` is submitted, once for
/// all its bake draws of the frame.
pub(crate) fn bake(list: &HostList) {
    let frame = crate::frame::current();
    let picked = pick(
        &RECENT.lock().unwrap_or_else(|e| e.into_inner()),
        frame,
        MOST,
    );
    let key = (std::ptr::from_ref(list) as usize, frame);
    let new = {
        let mut lists = LISTS.lock().unwrap_or_else(|e| e.into_inner());
        lists.retain(|((_, f), _)| f + 60 >= frame);
        match lists.iter().position(|(k, _)| *k == key) {
            Some(i) => {
                merge(&mut lists[i].1, picked, MOST);
                false
            }
            None => {
                lists.push((key, picked));
                true
            }
        }
    };
    if new {
        looks::recorded(frame);
        list.defer_host(move || submitted(key));
    }
}

/// At the submission of a list with bake draws: its slots looked at again.
fn submitted(key: (usize, u64)) {
    let slots = {
        let mut lists = LISTS.lock().unwrap_or_else(|e| e.into_inner());
        let i = lists.iter().position(|(k, _)| *k == key);
        i.map(|i| lists.swap_remove(i).1)
    };
    let Some(slots) = slots else { return };
    let began = std::time::Instant::now();
    let (changed, unlooked) = changed(&slots, crate::texture::fingerprint, budget());
    looks::submitted(key.1, slots, changed, unlooked, began.elapsed());
}

/// The milliseconds a submission may spend looking (`VICTORY_BAKE_LATE_MS`,
/// 25).
fn budget() -> std::time::Duration {
    static MS: std::sync::OnceLock<u64> = std::sync::OnceLock::new();
    let ms = *MS.get_or_init(|| {
        std::env::var("VICTORY_BAKE_LATE_MS")
            .ok()
            .and_then(|v| v.trim().parse().ok())
            .unwrap_or(25)
    });
    std::time::Duration::from_millis(ms)
}

#[cfg(test)]
#[path = "late_tests.rs"]
mod tests;
