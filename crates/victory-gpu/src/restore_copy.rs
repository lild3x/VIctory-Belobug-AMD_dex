//! A copy into a title texture ([`super`]): armed if an upload of it waits
//! in another list, with a keep that the copy's result is snapshotted into.

use std::sync::Arc;

use windows::Win32::Graphics::Direct3D12::ID3D12Resource;
use windows::core::Interface;

use super::keep::{self, Kept};
use super::{restores, say, with};
use crate::host::HostList;
use crate::object::This;
use crate::resource::HostTexture;

/// The card's copy into subresource `sub` (`None`: all) of title texture
/// `resource`, whose host copy is `to`, was just recorded into `list` (and
/// the texture marked as one the host copied into).
pub(crate) fn copied(list: &HostList, resource: This, to: &ID3D12Resource, sub: Option<u32>) {
    if !super::on() || !crate::texture::title_written(to) {
        return;
    }
    let Some(host) = crate::resource::made_copy(resource) else {
        return;
    };
    if host.texture.as_raw() != to.as_raw() {
        return;
    }
    let (texture, at) = (resource as usize, Arc::as_ptr(&host) as usize);
    let snapped = keep_for(list, resource, &host).and_then(|(kept, fresh)| {
        let part = if fresh { None } else { sub };
        keep::snapshot(list, resource, to, &kept, part).then_some((kept, part))
    });
    let told = snapped.as_ref().map(|(kept, part)| (kept.id(), *part));
    // The list holds the keep until it is reset.
    let held = snapped.map(|(kept, _)| kept);
    list.defer_host(move || {
        let _held = &held;
        with(|b| b.copy_ran(texture, at, sub, told));
    });
}

/// The keep of host copy `host` of `resource` if the texture is armed for it,
/// else made (and the texture armed) if an upload of it waits in a list other
/// than `list`; and whether it was made here, so that its first snapshot is
/// of the whole texture.
fn keep_for(list: &HostList, resource: This, host: &Arc<HostTexture>) -> Option<(Kept, bool)> {
    let (texture, at) = (resource as usize, Arc::as_ptr(host) as usize);
    if let Some(keep) = with(|b| b.armed(texture, at)) {
        return keep.map(|k| (k, false));
    }
    let waiting = crate::keeps::waits_elsewhere(list, resource);
    if waiting == 0 {
        return None;
    }
    let made = if restores() { keep::make(host) } else { Err("counted only") };
    let refused = made.as_ref().err().copied();
    let (fresh, keep) = with(|b| b.arm(texture, at, made.ok().map(|k| (k.id(), k))));
    if fresh {
        say::armed(texture, &host.texture, waiting, refused);
    }
    // Every upload it waited for reached the queue meanwhile.
    if crate::keeps::noted(resource) == 0 {
        with(|b| b.disarm(texture));
    }
    keep.map(|k| (k, fresh))
}
