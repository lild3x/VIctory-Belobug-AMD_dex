//! The check of the title's bake by stage (`VICTORY_BAKE_CHECK` with 4;
//! diagnostics). A bake draws into its targets (read back after each bake
//! draw: the `out` lines); the card compresses that into blocks and copies
//! it level by level into a block-compressed texture of the title's, whose
//! level 0 is read back right after its copy (a copy from a texture into
//! level 0 of such a texture, in a list with a bake draw that frame), and
//! from lists recorded 2, 8 and 30 frames later: a line per texture.

#[path = "stages_back.rs"]
mod back;
#[path = "stages_say.rs"]
mod say;

pub(super) use say::target_landed;

use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

use windows::Win32::Graphics::Direct3D12::ID3D12Resource;

use super::Back;
use super::bc::Blocks;
use crate::host::HostList;
use crate::object::This;

/// Frames after the copy of the later looks.
const AFTER: [u64; 3] = [2, 8, 30];
/// Destinations followed at most.
const MOST: usize = 256;

/// A destination followed: its number, the bakes before its copy, the
/// texture (and its host copy, which a later look must find the same), where
/// and when it was copied, and its four looks.
struct Dest {
    serial: u64,
    bakes: Vec<u64>,
    resource: usize,
    host: usize,
    list: usize,
    frame: u64,
    format: u32,
    asked: [bool; 4],
    looks: [Option<Blocks>; 4],
}

static DESTS: Mutex<Vec<Dest>> = Mutex::new(Vec::new());
static SERIAL: AtomicU64 = AtomicU64::new(0);
/// The bake draws of each list since its last destination, with the frame.
static BAKES: Mutex<Vec<(usize, u64, Vec<u64>)>> = Mutex::new(Vec::new());
/// The first frame a later look is due at (`u64::MAX`: none).
static NEXT: AtomicU64 = AtomicU64::new(u64::MAX);

fn lock<T>(m: &'static Mutex<T>) -> std::sync::MutexGuard<'static, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// The host copy of `resource` if it is made, by address (0: none).
fn host_of(resource: This) -> usize {
    crate::resource::made_copy(resource).map_or(0, |c| std::sync::Arc::as_ptr(&c) as usize)
}

/// The title released `resource`: no longer followed (a later look would
/// read the freed resource).
pub(crate) fn forget(resource: usize) {
    lock(&DESTS).retain(|d| d.resource != resource);
}

/// Bake draw `bake` was recorded into `list`.
pub(crate) fn bake_drawn(list: &HostList, bake: u64) {
    let (at, frame) = (std::ptr::from_ref(list) as usize, crate::frame::current());
    let mut bakes = lock(&BAKES);
    bakes.retain(|(_, f, _)| f + 2 >= frame);
    match bakes.iter_mut().find(|(l, f, _)| *l == at && *f == frame) {
        Some((_, _, list)) => list.push(bake),
        None => bakes.push((at, frame, vec![bake])),
    }
}

/// The title copied from a texture (`from_texture`) into subresource `sub`
/// of `resource`, whose host copy is `texture`, in `list`.
pub(crate) fn copied(
    list: &HostList,
    resource: This,
    texture: &ID3D12Resource,
    sub: u32,
    from_texture: bool,
) {
    // SAFETY: a live resource.
    let desc = unsafe { texture.GetDesc() };
    let format = desc.Format.0 as u32;
    let all = crate::bake::stages_check();
    if sub != 0 || !from_texture || super::bc::layout(format).is_none() || !followed(desc.Width, all) {
        return;
    }
    let (at, frame) = (std::ptr::from_ref(list) as usize, crate::frame::current());
    let mut bakes_now = lock(&BAKES);
    let Some(mine) = bakes_now.iter_mut().find(|(l, f, _)| *l == at && *f == frame) else {
        return;
    };
    let bakes = std::mem::take(&mut mine.2);
    drop(bakes_now);
    // (With 4 every copy is noted where it is recorded.)
    if !all {
        super::overwrites::copied(list, resource);
    }
    let serial = SERIAL.fetch_add(1, Relaxed);
    let (resource_at, host) = (resource as usize, host_of(resource));
    let asked = [true, false, false, false];
    let looks = [None; 4];
    let dest = Dest {
        serial,
        bakes,
        resource: resource_at,
        host,
        list: at,
        frame,
        format,
        asked,
        looks,
    };
    let mut dests = lock(&DESTS);
    if dests.len() >= MOST {
        dests.remove(0);
    }
    dests.push(dest);
    NEXT.fetch_min(frame + AFTER[0], Relaxed);
    drop(dests);
    back::read_back(list, resource, (serial, 0));
}

/// Whether a destination `width` texels wide is followed: all of them with
/// the whole check (`all`), with the light one those 512 wide and more.
pub(super) fn followed(width: u64, all: bool) -> bool {
    all || width >= 512
}

/// The later look (1 to 3) due at `frame` of a destination copied at
/// `copied` that has had the looks `asked`.
pub(super) fn due_look(asked: [bool; 4], copied: u64, frame: u64) -> Option<usize> {
    (1..4).find(|&s| !asked[s] && frame >= copied + AFTER[s - 1])
}

/// Before a draw recorded into `list`: the later looks that are due are
/// recorded into it, and the lines of the destinations done or given up.
/// (Under the lock [`forget`] takes: a texture released meanwhile is not
/// read.)
pub(crate) fn due(list: &HostList) {
    let frame = crate::frame::current();
    if NEXT.load(Relaxed) > frame {
        return;
    }
    let mut next = u64::MAX;
    let mut dests = lock(&DESTS);
    for d in dests.iter_mut() {
        if let Some(s) = due_look(d.asked, d.frame, frame) {
            d.asked[s] = true;
            if host_of(d.resource as This) == d.host {
                back::read_back(list, d.resource as This, (d.serial, s));
            }
        }
        let later = due_look(d.asked, d.frame, u64::MAX);
        // (With no look left, its line is due when it is given up.)
        next = next.min(later.map_or(d.frame + 91, |s| d.frame + AFTER[s - 1]));
    }
    say::done(&mut dests, frame);
    NEXT.store(next, Relaxed);
}

/// A look at a destination's level 0 has landed: `back`, `bytes`.
pub(super) fn landed(back: &Back, bytes: &[u8]) {
    let Some((serial, stage)) = back.dest else {
        return;
    };
    let [_, _, w, h] = back.rect;
    let size = [w as usize, h as usize];
    let measured = super::bc::measure(back.format, size, back.pitch as usize, bytes);
    let mut dests = lock(&DESTS);
    if let Some(d) = dests.iter_mut().find(|d| d.serial == serial) {
        d.looks[stage] = measured;
    }
    say::done(&mut dests, back.frame);
}

#[cfg(test)]
#[path = "stages_tests.rs"]
mod tests;
