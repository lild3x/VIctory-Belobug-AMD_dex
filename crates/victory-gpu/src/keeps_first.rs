//! The card's first copy into a title texture ([`super`]): a line for each
//! one into a texture 256 texels wide or more (and each replaced one), and a
//! new host copy when an upload of the texture waits in another list.

use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

use windows::Win32::Graphics::Direct3D12::ID3D12Resource;

use crate::host::HostList;
use crate::object::This;

/// A texture as it is before the card's first copy into it: its host copy's
/// size, levels and format, whether the copy's list used it already, and
/// whether it has a staging buffer.
#[derive(Clone, Copy)]
pub(crate) struct Before {
    width: u64,
    height: u32,
    levels: u16,
    format: i32,
    used: bool,
    staged: bool,
}

impl Before {
    pub(crate) fn of(list: &HostList, resource: This, texture: &ID3D12Resource) -> Before {
        // SAFETY: a live resource.
        let d = unsafe { texture.GetDesc() };
        Before {
            width: d.Width,
            height: d.Height,
            levels: d.MipLevels,
            format: d.Format.0,
            used: list.used(resource as usize),
            staged: crate::texture::is_staged(resource),
        }
    }
}

/// Whether a first copy gets its line: into a texture 256 texels wide or
/// more, or one given a new host copy.
pub(super) fn said(width: u64, replaced: bool) -> bool {
    width >= 256 || replaced
}

/// Since the start: textures given a new host copy at their first copy.
static REPLACED: AtomicU64 = AtomicU64::new(0);

/// The card's first copy into title texture `resource` (as it was `before`)
/// is about to be recorded into `list`. Marks the texture as one the host
/// copied into, and then, if an upload of it is noted in another list (or
/// one ahead is on its way), gives it a new host copy. Returns the old host
/// texture if it did.
pub(crate) fn first_copy(
    list: &HostList,
    resource: This,
    before: Before,
) -> Option<ID3D12Resource> {
    // First: an upload that takes the new host copy finds it marked.
    crate::texture::host_written(resource);
    let at = std::ptr::from_ref(list) as usize;
    let others = super::with(|n| n.elsewhere(resource as usize, at));
    let ahead = crate::resource::made_copy(resource)
        .is_some_and(|c| c.ahead.load(Relaxed) == crate::texture::ahead::PENDING);
    let wanted = !others.is_empty() || ahead;
    let old = if wanted {
        crate::resource::replace_for_copy(resource)
    } else {
        None
    };
    let start = crate::resource::texture_memory(resource).map_or(0, |(m, _)| m as u64);
    if old.is_some() && start != 0 {
        list.defer_host(move || crate::descriptor::host::levels_changed_after(start));
    }
    let replaced = u64::from(old.is_some());
    let n = REPLACED.fetch_add(replaced, Relaxed) + replaced;
    if !said(before.width, old.is_some()) {
        return old;
    }
    let placed = if old.is_some() {
        crate::descriptor::placed_slots_at(start)
    } else {
        0
    };
    let lists: Vec<String> = others.iter().map(|l| format!("{l:#x}")).collect();
    let b = before;
    tracing::info!(
        "copy keeps: first copy texture={:#x} size={}x{} levels={} format={} frame={} list={at:#x} replaced={} uploads_elsewhere=[{}] ahead={ahead} staged={} used={} placed_slots={placed} replaced_so_far={n} (VICTORY_COPY_KEEPS={})",
        resource as usize,
        b.width,
        b.height,
        b.levels,
        b.format,
        crate::frame::current(),
        if old.is_some() { "yes" } else { "no" },
        lists.join(" "),
        b.staged,
        b.used,
        super::mode()
    );
    old
}

/// The new host copy of `resource` after [`first_copy`] gave it one in
/// place of `old`, with zeros recorded into it in `list` before the copy
/// writes it; its slots are looked at once the list has run
/// ([`super::slots`]).
pub(crate) fn new_copy<'a>(
    list: &HostList,
    resource: This,
    old: ID3D12Resource,
) -> Option<&'a ID3D12Resource> {
    use windows::core::Interface;
    const COPY_DEST: u32 = 0x400;
    static LOST: AtomicU64 = AtomicU64::new(0);
    let (Some(to), Some(host)) = (
        crate::resource::host_resource(resource),
        crate::host::host(),
    ) else {
        let n = LOST.fetch_add(1, Relaxed) + 1;
        tracing::warn!(
            "copy keeps: no new host copy texture={:#x} frame={}: the card's copy into it is dropped (lost_so_far={n})",
            resource as usize,
            crate::frame::current()
        );
        return None;
    };
    crate::list::ensure_state(list, resource, COPY_DEST);
    let _ = list.first_use(resource as usize);
    crate::texture::zeros(list, host, to);
    super::slots::watch(list, resource as usize, old, to.as_raw() as usize);
    Some(to)
}
