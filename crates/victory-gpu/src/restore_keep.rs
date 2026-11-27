//! The keep ([`super`]): a texture with the description of a host copy, in
//! the common state between lists, that holds what the card's copies wrote
//! into it; the snapshots into it, and the list that copies it back.

use std::sync::Arc;
use std::sync::atomic::Ordering::Relaxed;

use windows::Win32::Graphics::Direct3D12::*;
use windows::core::Interface;

use super::book::Marks;
use super::say;
use crate::host::{Host, HostList, transition};
use crate::object::This;
use crate::resource::HostTexture;

const COMMON: D3D12_RESOURCE_STATES = D3D12_RESOURCE_STATE_COMMON;
const COPY_DEST: D3D12_RESOURCE_STATES = D3D12_RESOURCE_STATE_COPY_DEST;
const COPY_SOURCE: D3D12_RESOURCE_STATES = D3D12_RESOURCE_STATE_COPY_SOURCE;

/// A keep, and the host copy it keeps (held: what a list names lives).
#[derive(Clone)]
pub(super) struct Kept {
    texture: ID3D12Resource,
    host: Arc<HostTexture>,
}

impl Kept {
    pub(super) fn id(&self) -> usize {
        self.texture.as_raw() as usize
    }
}

/// A keep for host copy `host`, or why there is none.
pub(super) fn make(host: &Arc<HostTexture>) -> Result<Kept, &'static str> {
    if host.tiled.is_some() {
        return Err("a host copy given tiles level by level");
    }
    let gpu = crate::host::host().ok_or("no host")?;
    // SAFETY: a live texture.
    let mut d = unsafe { host.texture.GetDesc() };
    if d.SampleDesc.Count > 1 || d.Dimension == D3D12_RESOURCE_DIMENSION_BUFFER {
        return Err("not a texture of one sample");
    }
    if d.Layout != D3D12_TEXTURE_LAYOUT_UNKNOWN {
        return Err("a layout of the card's");
    }
    d.Alignment = 0;
    let heap = D3D12_HEAP_PROPERTIES {
        Type: D3D12_HEAP_TYPE_DEFAULT,
        ..Default::default()
    };
    let mut made: Option<ID3D12Resource> = None;
    // SAFETY: a host copy's own description; the out pointer is ours.
    let created = unsafe { gpu.device.CreateCommittedResource(&heap, D3D12_HEAP_FLAG_NONE, &d, COMMON, None, &mut made) };
    let texture = created.ok().and(made).ok_or("the host made none")?;
    crate::host::name(&texture, || format!("copy restore keep {}x{} f{}", d.Width, d.Height, d.Format.0));
    say::count(say::KEEPS);
    Ok(Kept { texture, host: host.clone() })
}

/// The subresources of a texture (of its first plane).
fn subresources(texture: &ID3D12Resource) -> u32 {
    // SAFETY: a live texture.
    let d = unsafe { texture.GetDesc() };
    let layers = if d.Dimension == D3D12_RESOURCE_DIMENSION_TEXTURE3D { 1 } else { u32::from(d.DepthOrArraySize) };
    u32::from(d.MipLevels.max(1)) * layers
}

/// Records into `list`, right behind a copy into `to`, the host copy of
/// `resource`, its snapshot into `kept`: of subresource `sub`, or (`None`)
/// of every one. False if it has no such subresource.
pub(super) fn snapshot(list: &HostList, resource: This, to: &ID3D12Resource, kept: &Kept, sub: Option<u32>) -> bool {
    if sub.is_some_and(|s| s >= subresources(to)) {
        return false;
    }
    crate::list::ensure_state(list, resource, COPY_SOURCE.0 as u32);
    let k = &kept.texture;
    // SAFETY: an open list; live textures of one description.
    unsafe {
        list.list.ResourceBarrier(&[transition(k, COMMON, COPY_DEST)]);
        copy(&list.list, k, to, sub);
        list.list.ResourceBarrier(&[transition(k, COPY_DEST, COMMON)]);
    }
    #[cfg(feature = "diagnostics")]
    list.note_op(|| format!("copy restore: {resource:?} sub {sub:?} into its keep"));
    say::count(say::SNAPSHOTS);
    true
}

/// `dst` from `src`, two textures of one description: subresource `sub`,
/// or (`None`) all.
///
/// # Safety
/// An open list; live textures in the copy states.
unsafe fn copy(list: &ID3D12GraphicsCommandList, dst: &ID3D12Resource, src: &ID3D12Resource, sub: Option<u32>) {
    let Some(sub) = sub else {
        // SAFETY: as the caller's.
        unsafe { list.CopyResource(dst, src) };
        return;
    };
    let at = |texture: &ID3D12Resource| D3D12_TEXTURE_COPY_LOCATION {
        // SAFETY: a borrowed pointer the location never releases.
        pResource: unsafe { std::mem::transmute_copy(texture) },
        Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
        Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { SubresourceIndex: sub },
    };
    // SAFETY: as the caller's.
    unsafe { list.CopyTextureRegion(&at(dst), 0, 0, 0, &at(src), None) };
}

/// A copy back for the list being submitted: of `kept`, what `marks` say,
/// for an upload of `texture` recorded into `list`.
pub(super) struct Back {
    texture: usize,
    list: usize,
    kept: Kept,
    marks: Marks,
    covered: bool,
}

impl Back {
    pub(super) fn new(texture: usize, list: usize, kept: Kept, marks: Marks, covered: bool) -> Back {
        Back { texture, list, kept, marks, covered }
    }
}

/// The list that does `backs`, for the submission to send right behind the
/// list they follow; it, and what it names, live until the submission has
/// run.
pub(super) fn put_back(host: &Host, backs: Vec<Back>) -> Option<ID3D12CommandList> {
    let recorded = record(host, &backs);
    let sent = recorded.as_ref().ok().and_then(|(_, list)| list.cast::<ID3D12CommandList>().ok());
    for b in &backs {
        let outcome = match sent {
            Some(_) => say::Outcome::Restored { covered: b.covered },
            None => say::Outcome::Left("no list to copy back with"),
        };
        say::late(b.texture, b.list, outcome);
    }
    match recorded {
        Ok(made) if sent.is_some() => {
            say::count(say::LISTS);
            crate::host::retire((made, backs));
        }
        Ok(_) => {}
        Err(e) => tracing::warn!("copy restore: no list to copy back with ({e})"),
    }
    sent
}

/// Records the copies back of `backs`, each texture once: the host copy
/// from the state the lists before left it in, there again after.
fn record(host: &Host, backs: &[Back]) -> windows::core::Result<(ID3D12CommandAllocator, ID3D12GraphicsCommandList)> {
    // SAFETY: plain creation; live textures; the states are the ones the
    // submission's lists so far left (`HostList::prelude`), under its lock.
    unsafe {
        let allocator: ID3D12CommandAllocator = host.device.CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT)?;
        let list: ID3D12GraphicsCommandList =
            host.device.CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, &allocator, None)?;
        let mut done: Vec<usize> = Vec::with_capacity(backs.len());
        for b in backs.iter().filter(|b| b.marks.any()) {
            if done.contains(&b.kept.id()) {
                continue;
            }
            done.push(b.kept.id());
            let (t, k) = (&b.kept.host.texture, &b.kept.texture);
            let real = D3D12_RESOURCE_STATES(b.kept.host.state.load(Relaxed) as i32);
            let moves = |into: bool| {
                let mut all = vec![if into { transition(k, COMMON, COPY_SOURCE) } else { transition(k, COPY_SOURCE, COMMON) }];
                if real != COPY_DEST {
                    all.push(if into { transition(t, real, COPY_DEST) } else { transition(t, COPY_DEST, real) });
                }
                all
            };
            list.ResourceBarrier(&moves(true));
            match b.marks.parts() {
                (true, _) => copy(&list, t, k, None),
                (false, each) => each.into_iter().for_each(|sub| copy(&list, t, k, Some(sub))),
            }
            list.ResourceBarrier(&moves(false));
        }
        list.Close()?;
        Ok((allocator, list))
    }
}
