//! The copy of level 0 of a bake's destination into a read-back buffer
//! ([`super`]), whole: its rows of blocks as the card holds them.

use windows::Win32::Graphics::Direct3D12::*;

use crate::bake_check::{Back, Shot};
use crate::host::HostList;
use crate::object::This;

/// Records into `list` the copy of level 0 of `resource` into a read-back
/// buffer, for look `dest` (the destination's number and the look's).
/// Nothing for a texture that is not block-compressed.
pub(super) fn read_back(list: &HostList, resource: This, dest: (u64, usize)) {
    const COPY_SOURCE: u32 = 0x800;
    const SHADER_RESOURCE: u32 = 0x40 | 0x80;
    let (Some(host), Some(texture)) = (
        crate::host::host(),
        crate::resource::host_resource(resource),
    ) else {
        return;
    };
    let Some((footprint, rows, size)) = layout_of(host, texture) else {
        return;
    };
    let pitch = footprint.Footprint.RowPitch;
    let Some(buffer) = host.read_back_buffer(u64::from(pitch) * u64::from(rows)) else {
        return;
    };
    crate::list::ensure_state(list, resource, COPY_SOURCE);
    record(list, texture, &buffer, footprint);
    // Left where shaders read it, not where the look put it: a later draw
    // of the list may pick it by index, which moves no state.
    crate::list::ensure_state(list, resource, SHADER_RESOURCE);
    let f = footprint.Footprint;
    let rect = [0, 0, f.Width.div_ceil(4), rows];
    let shot = Shot {
        bake: 0,
        how: ("dest", "-"),
        target: 0,
        level: 0,
        slice: 0,
    };
    let (frame, dest) = (crate::frame::current(), Some(dest));
    let (format, bpp) = (f.Format.0 as u32, size as u32);
    list.bake_back(Back {
        buffer,
        frame,
        rect,
        format,
        bpp,
        pitch,
        shot,
        dest,
    });
}

/// Level 0 of `texture` as a read back lays it out, its rows of blocks, and
/// the bytes of a block; none if it is not block-compressed.
fn layout_of(
    host: &crate::host::Host,
    texture: &ID3D12Resource,
) -> Option<(D3D12_PLACED_SUBRESOURCE_FOOTPRINT, u32, usize)> {
    // SAFETY: a live resource.
    let desc = unsafe { texture.GetDesc() };
    let (size, _) = crate::bake_check::bc::layout(desc.Format.0 as u32)?;
    let mut footprint = D3D12_PLACED_SUBRESOURCE_FOOTPRINT::default();
    let mut rows = 0u32;
    // SAFETY: outputs for one subresource.
    unsafe {
        host.device.GetCopyableFootprints(
            &desc,
            0,
            1,
            0,
            Some(&mut footprint),
            Some(&mut rows),
            None,
            None,
        )
    };
    Some((footprint, rows, size))
}

/// Records the copy of subresource 0 of `texture` into `buffer`, laid out
/// as `footprint`.
fn record(
    list: &HostList,
    texture: &ID3D12Resource,
    buffer: &ID3D12Resource,
    footprint: D3D12_PLACED_SUBRESOURCE_FOOTPRINT,
) {
    let to = D3D12_TEXTURE_COPY_LOCATION {
        // SAFETY: a borrowed pointer the location never releases.
        pResource: unsafe { std::mem::transmute_copy(buffer) },
        Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
        Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
            PlacedFootprint: footprint,
        },
    };
    let from = D3D12_TEXTURE_COPY_LOCATION {
        // SAFETY: as above.
        pResource: unsafe { std::mem::transmute_copy(texture) },
        Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
        Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
            SubresourceIndex: 0,
        },
    };
    // SAFETY: an open list; the texture is in the copy-source state and the
    // buffer holds the subresource's rows.
    unsafe { list.list.CopyTextureRegion(&to, 0, 0, 0, &from, None) };
}
