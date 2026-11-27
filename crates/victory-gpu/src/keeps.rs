//! `VICTORY_COPY_KEEPS=1` (off by default): what the card's first copy into
//! a title texture writes is not written over by an upload from title
//! memory recorded before it. An upload is recorded into a list only while
//! its texture is not one the host copied into (`crate::texture::upload_from`),
//! but runs when that list does: recorded into another list before the
//! copy and submitted after the copy's, it wrote the texture's memory (another
//! texture's bytes) over the bake (runs xtx68, every destination that changed
//! after its copy). Here an upload is noted from before it takes the host
//! copy until its list is submitted or reset; the first copy, finding one
//! noted in another list, gives the texture a new host copy, which it and
//! everything recorded after it write and read: the upload fills the old
//! one, which its list holds. The slots that show the texture by a placed
//! view are made again from the new one once the copy's list has run
//! (`crate::descriptor::host::levels_changed_after`); until then they show
//! the old one. The title's slots that show it by a view of the texture
//! object are not: with `VICTORY_COPY_KEEPS=2` they are too ([`slots`]).

use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

use crate::host::HostList;
use crate::object::This;

#[path = "keeps_first.rs"]
mod first;
#[path = "keeps_slots.rs"]
pub(crate) mod slots;

pub(crate) use first::{Before, first_copy, new_copy};

/// `VICTORY_COPY_KEEPS`: 0 (off, the default), 1, or 2 (as 1, and the
/// title's slots still showing a replaced host copy are made again).
pub(crate) fn mode() -> u8 {
    static MODE: std::sync::OnceLock<u8> = std::sync::OnceLock::new();
    *MODE.get_or_init(|| mode_of(std::env::var("VICTORY_COPY_KEEPS").ok().as_deref()))
}

fn mode_of(switch: Option<&str>) -> u8 {
    match switch {
        Some("1") => 1,
        Some("2") => 2,
        _ => 0,
    }
}

/// Whether the switch is on (1 or 2).
pub(crate) fn on() -> bool {
    mode() != 0
}

/// The uploads noted, by texture: each one's number and list.
#[derive(Default)]
pub(crate) struct Noted(HashMap<usize, Vec<(u64, usize)>>);

impl Noted {
    pub(crate) fn note(&mut self, texture: usize, id: u64, list: usize) {
        self.0.entry(texture).or_default().push((id, list));
    }

    /// Forgets upload `id` of `texture`: how many of it are left.
    pub(crate) fn forget(&mut self, texture: usize, id: u64) -> usize {
        let Some(all) = self.0.get_mut(&texture) else {
            return 0;
        };
        all.retain(|&(i, _)| i != id);
        let left = all.len();
        if left == 0 {
            self.0.remove(&texture);
        }
        left
    }

    /// How many uploads of `texture` are noted.
    pub(crate) fn count(&self, texture: usize) -> usize {
        self.0.get(&texture).map_or(0, Vec::len)
    }

    /// The lists other than `list` with an upload of `texture` noted.
    pub(crate) fn elsewhere(&self, texture: usize, list: usize) -> Vec<usize> {
        let all = self.0.get(&texture).map_or(&[][..], Vec::as_slice);
        all.iter().map(|&(_, l)| l).filter(|&l| l != list).collect()
    }
}

static NOTED: Mutex<Option<Noted>> = Mutex::new(None);
static IDS: AtomicU64 = AtomicU64::new(0);

fn with<R>(f: impl FnOnce(&mut Noted) -> R) -> R {
    f(NOTED
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get_or_insert_with(Default::default))
}

/// An upload of a texture, noted until this is dropped; for
/// `VICTORY_COPY_RESTORE` (`crate::restore`) with the host copy it writes
/// (0: for this switch) and its list, both by address.
pub(crate) struct Upload {
    texture: usize,
    id: u64,
    host: usize,
    list: usize,
}

impl Drop for Upload {
    fn drop(&mut self) {
        let left = with(|n| n.forget(self.texture, self.id));
        if self.host != 0 {
            crate::restore::unnoted(self.texture, left);
        }
    }
}

/// An upload of `resource` into its host copy `host` (by address), about to
/// be recorded into `list`, for `crate::restore`: noted until the returned
/// value is dropped.
pub(crate) fn note(list: &HostList, resource: This, host: usize) -> Upload {
    let (texture, id) = (resource as usize, IDS.fetch_add(1, Relaxed));
    let list = std::ptr::from_ref(list) as usize;
    with(|n| n.note(texture, id, list));
    Upload { texture, id, host, list }
}

/// How many uploads of `resource` are noted in lists other than `list`.
pub(crate) fn waits_elsewhere(list: &HostList, resource: This) -> usize {
    with(|n| n.elsewhere(resource as usize, std::ptr::from_ref(list) as usize).len())
}

/// How many uploads of `resource` are noted.
pub(crate) fn noted(resource: This) -> usize {
    with(|n| n.count(resource as usize))
}

/// An upload of `resource` is about to be recorded into `list` (before its
/// host copy is taken): noted until the returned value is dropped.
pub(crate) fn begin(list: &HostList, resource: This) -> Option<Upload> {
    if !on() {
        return None;
    }
    let (texture, id) = (resource as usize, IDS.fetch_add(1, Relaxed));
    let list = std::ptr::from_ref(list) as usize;
    with(|n| n.note(texture, id, list));
    Some(Upload { texture, id, host: 0, list })
}

impl Upload {
    fn done(&self) {
        let left = with(|n| n.forget(self.texture, self.id));
        if self.host != 0 {
            crate::restore::upload_ran(self.texture, self.host, self.list);
            crate::restore::unnoted(self.texture, left);
        }
    }
}

/// The step that unnotes `upload` when it runs (its list is submitted) or is
/// dropped (the list is reset without that): it holds the whole of `upload`.
pub(crate) fn until_done(upload: Upload) -> impl Fn() + Send + 'static {
    // A call on `upload` itself: a closure that named only its field (a
    // number) would copy that and leave `upload` to be dropped here, which
    // unnoted it at once.
    move || upload.done()
}

/// The upload `upload` was recorded into `list`: noted until the list is
/// submitted (or reset without that).
pub(crate) fn recorded(list: &HostList, upload: Upload) {
    list.defer_host(until_done(upload));
}

/// The title is releasing `resource` (first thing in its release, before
/// its host copy goes and its mark as one the host copied into is taken
/// off, `crate::texture::forget`): if it was replaced, a line, after any
/// look under way.
pub(crate) fn released(resource: usize) {
    static SO_FAR: AtomicU64 = AtomicU64::new(0);
    if !slots::lock(&slots::LIVE).contains_key(&resource) {
        return;
    }
    let _looking = slots::lock(&slots::LOOKING);
    let Some(at) = slots::lock(&slots::LIVE).remove(&resource) else {
        return;
    };
    let noted = with(|n| n.count(resource));
    let n = SO_FAR.fetch_add(1, Relaxed) + 1;
    if n <= 20 || n.is_multiple_of(100) {
        tracing::info!(
            "copy keeps: host_written cleared texture={resource:#x} frame={} replaced_at={at} by=title_release uploads_still_noted={noted} by_title_release_so_far={n}",
            crate::frame::current()
        );
    }
}

#[cfg(test)]
#[path = "keeps_tests.rs"]
mod tests;
