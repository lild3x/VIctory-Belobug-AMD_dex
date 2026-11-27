//! What may write over a texture the card wrote by a copy
//! (`VICTORY_BAKE_CHECK` with 4; a build with diagnostics, off). An upload
//! from title memory is recorded into a list only while its texture is not
//! one the host copied into (`crate::texture::upload_from`), but it runs
//! when its list does: one recorded into another list before the copy, and
//! submitted after the copy's list, writes title memory over what the copy
//! wrote. Each such upload gets a line when it is submitted (or, ahead,
//! when its copy queue takes it): the texture, the frame and list it was
//! recorded in, and the copy's list and whether that was submitted before.
//! And each copy into a level that got no memory of the card
//! (`crate::tiles`), which the card drops.

use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

use crate::host::HostList;
use crate::object::This;

/// The last copy into a texture: its list, frame, and whether the list was
/// submitted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Wrote {
    pub(super) list: usize,
    pub(super) frame: u64,
    pub(super) submitted: bool,
    /// The host copy it wrote (by address).
    pub(super) live: usize,
}

/// The copies by texture, and the textures by their title memory.
#[derive(Default)]
pub(super) struct Copies {
    by_texture: HashMap<usize, Wrote>,
    by_memory: HashMap<u64, usize>,
}

impl Copies {
    pub(super) fn copied(&mut self, texture: usize, memory: u64, copy: Wrote) {
        self.by_texture.insert(texture, copy);
        if memory != 0 {
            self.by_memory.insert(memory, texture);
        }
    }

    /// The copy into `texture` recorded into `list` in `frame` was submitted.
    pub(super) fn submitted(&mut self, texture: usize, list: usize, frame: u64) {
        let last = self.by_texture.get_mut(&texture);
        if let Some(c) = last.filter(|c| c.list == list && c.frame == frame) {
            c.submitted = true;
        }
    }

    pub(super) fn of(&self, texture: usize) -> Option<Wrote> {
        self.by_texture.get(&texture).copied()
    }

    pub(super) fn at(&self, memory: u64) -> Option<usize> {
        self.by_memory.get(&memory).copied()
    }

    /// `texture` was released.
    pub(super) fn forget(&mut self, texture: usize) {
        self.by_texture.remove(&texture);
        self.by_memory.retain(|_, t| *t != texture);
    }
}

static COPIES: Mutex<Option<Copies>> = Mutex::new(None);

fn with<R>(f: impl FnOnce(&mut Copies) -> R) -> R {
    f(COPIES
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get_or_insert_with(Default::default))
}

/// Since the start: uploads run over a texture the card wrote, of them
/// after the copy's list was submitted; copies into levels without memory.
static SO_FAR: [AtomicU64; 3] = [const { AtomicU64::new(0) }; 3];

/// The title released `resource`.
pub(crate) fn forget(resource: usize) {
    with(|c| c.forget(resource));
}

/// Whether the `n`th line of a kind is written: the first 200, then one in
/// 1000.
pub(super) fn said(n: u64) -> bool {
    n <= 200 || n % 1000 == 0
}

/// A copy into `resource` was recorded into `list`.
pub(crate) fn copied(list: &HostList, resource: This) {
    let (at, frame) = (std::ptr::from_ref(list) as usize, crate::frame::current());
    let memory = crate::resource::texture_memory(resource).map_or(0, |(m, _)| m as u64);
    let texture = resource as usize;
    let live = crate::resource::made_copy(resource).map_or(0, |c| std::sync::Arc::as_ptr(&c) as usize);
    with(|c| {
        c.copied(
            texture,
            memory,
            Wrote {
                list: at,
                frame,
                submitted: false,
                live,
            },
        )
    });
    list.defer_host(move || with(|c| c.submitted(texture, at, frame)));
}

/// Where an upload was recorded (its list; 0: ahead), the host copy it
/// writes, and the state its texture was created in (`u32::MAX`: unknown).
#[derive(Clone, Copy)]
struct Via {
    list: usize,
    copy: usize,
    created: u32,
}

/// An upload from title memory into host copy `copy` of `resource` was
/// recorded into `list`.
pub(crate) fn upload_recorded(list: &HostList, resource: This, copy: usize) {
    let (at, frame) = (std::ptr::from_ref(list) as usize, crate::frame::current());
    let texture = resource as usize;
    let created = crate::resource::created_state(resource).unwrap_or(u32::MAX);
    let via = Via { list: at, copy, created };
    list.defer_host(move || runs(texture, via, frame));
}

/// The copy queue takes an upload ahead into host copy `copy` of the
/// texture at `memory`.
pub(crate) fn ahead_runs(memory: usize, copy: usize) {
    if let Some(texture) = with(|c| c.at(memory as u64)) {
        let via = Via { list: 0, copy, created: u32::MAX };
        runs(texture, via, crate::frame::current());
    }
}

/// An upload into `texture`, recorded in frame `frame` (`via`: into which
/// list, or ahead), is submitted.
fn runs(texture: usize, via: Via, frame: u64) {
    if !crate::texture::host_wrote(texture) {
        return;
    }
    let copy = with(|c| c.of(texture));
    // (With the light check, only the destinations it follows.)
    if copy.is_none() && !crate::bake::stages_check() {
        return;
    }
    let after = copy.is_some_and(|c| c.submitted);
    let n = SO_FAR[0].fetch_add(1, Relaxed) + 1;
    let late = SO_FAR[1].fetch_add(u64::from(after), Relaxed) + u64::from(after);
    // Those that run after the copy are each said (the first 5,000); the
    // others (most: the upload a first copy records before it, in its own
    // list) thin out.
    if !((after && late <= 5000) || (!after && said(n - late))) {
        return;
    }
    // Into the host copy the copy wrote, or an older one (`crate::keeps`).
    let into = match copy {
        Some(c) if c.live == via.copy => "live",
        Some(_) => "old",
        None => "-",
    };
    let place = if via.list == 0 { "ahead".into() } else { format!("list={:#x}", via.list) };
    let copy = copy.map_or("none".into(), |c| {
        format!(
            "{:#x}@f{} copy_submitted_before={}",
            c.list, c.frame, c.submitted
        )
    });
    tracing::warn!(
        "bake check: upload_over texture={texture:#x} recorded_frame={frame} now={} {place} into={into} created_state={:#x} copy_list={copy} uploads_over_so_far={n} after_copy_submitted_so_far={late}",
        crate::frame::current(),
        via.created
    );
}

/// A copy into the levels `levels` (a bit each) of `resource` finds them
/// without memory (`why`): the card drops it.
pub(crate) fn levels_lost(resource: usize, levels: u32, why: &str) {
    let n = SO_FAR[2].fetch_add(1, Relaxed) + 1;
    if said(n) {
        tracing::warn!(
            "bake check: level_lost texture={resource:#x} levels={levels:#x} why={why} frame={} lost_so_far={n}",
            crate::frame::current()
        );
    }
}

#[cfg(test)]
#[path = "overwrites_tests.rs"]
mod tests;
