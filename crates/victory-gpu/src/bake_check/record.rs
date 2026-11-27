//! The copy of a bake draw's rectangle into a read-back buffer ([`super`]),
//! from the level and array slice each render target view writes.

use windows::Win32::Graphics::Direct3D12::*;

use super::{Back, Shot, covered, measure};
use crate::object::This;

/// How a bake was drawn (`mesh`, `draw`, `indexed`) and its pixel program.
pub(crate) type How = (&'static str, &'static str);

/// The level and the array slice a render target view's description
/// (its six words: format, dimension, then the dimension's) writes.
pub(super) fn level_and_slice(words: [u32; 6]) -> (u32, u32) {
    const TEXTURE_2D: u32 = 4;
    const TEXTURE_2D_ARRAY: u32 = 5;
    match words[1] {
        TEXTURE_2D => (words[2], 0),
        TEXTURE_2D_ARRAY => (words[2], words[3]),
        _ => (0, 0),
    }
}

/// The title texture the render target view at `handle` writes, with its
/// level and slice.
fn view_of(handle: u64) -> Option<(This, u32, u32)> {
    let record = crate::descriptor::rtv_record(handle)?;
    let desc = record.desc()?;
    // SAFETY: the description is 24 plain bytes in this layout.
    let words = unsafe { (&raw const desc).cast::<[u32; 6]>().read_unaligned() };
    let (level, slice) = level_and_slice(words);
    Some((record.resource, level, slice))
}

/// After bake draw number `bake` (`how`): the rectangle it covered of what
/// each of the views at `handles` writes is copied into a read-back buffer,
/// recorded into `list` (the next draw moves the target back to its render
/// state). Without colour targets (the depth pass), a line says so.
pub(crate) fn after_draw(
    list: &crate::host::HostList,
    bake: u64,
    how: How,
    handles: &[u64],
    viewport: Option<&D3D12_VIEWPORT>,
    scissor: Option<&windows::Win32::Foundation::RECT>,
) {
    let views: Vec<_> = handles
        .iter()
        .enumerate()
        .filter_map(|(i, &h)| Some((i, view_of(h)?)))
        .collect();
    if views.is_empty() {
        let frame = crate::frame::current();
        tracing::info!(
            "bake check: out bake={bake} frame={frame} draw={} pixel={} targets=none",
            how.0,
            how.1
        );
        return;
    }
    for (target, (t, level, slice)) in views {
        let shot = Shot {
            bake,
            how,
            target,
            level,
            slice,
        };
        copy_target(list, t, shot, viewport, scissor);
    }
}

/// Copies the covered rectangle of `t`'s level and slice in `shot`.
fn copy_target(
    list: &crate::host::HostList,
    t: This,
    shot: Shot,
    viewport: Option<&D3D12_VIEWPORT>,
    scissor: Option<&windows::Win32::Foundation::RECT>,
) {
    const COPY_SOURCE: u32 = 0x800;
    let (Some(host), Some(texture)) = (crate::host::host(), crate::resource::host_resource(t))
    else {
        return;
    };
    // SAFETY: a live resource.
    let desc = unsafe { texture.GetDesc() };
    let format = desc.Format.0 as u32;
    let Some(bpp) = read_back_kind(&desc) else {
        return;
    };
    let (width, height) = (
        (desc.Width >> shot.level).max(1),
        (desc.Height >> shot.level).max(1),
    );
    let Some(rect) = covered(viewport, scissor, width, height) else {
        return;
    };
    let pitch = (rect[2] * bpp).next_multiple_of(256);
    let Some(buffer) = host.read_back_buffer(u64::from(pitch) * u64::from(rect[3])) else {
        return;
    };
    crate::list::ensure_state(list, t, COPY_SOURCE);
    let sub = shot.level + shot.slice * u32::from(desc.MipLevels);
    record_copy(list, texture, &buffer, (sub, desc.Format), rect, pitch);
    let frame = crate::frame::current();
    list.bake_back(Back {
        buffer,
        frame,
        rect,
        format,
        bpp,
        pitch,
        shot,
        dest: None,
    });
}

/// The bytes of a pixel of a target of `desc`, if it is of a kind read
/// back (a colour format, one sample, two dimensions).
fn read_back_kind(desc: &D3D12_RESOURCE_DESC) -> Option<u32> {
    let bpp = measure::pixel_bytes(desc.Format.0 as u32);
    let plain = desc.SampleDesc.Count == 1 && desc.Dimension == D3D12_RESOURCE_DIMENSION_TEXTURE2D;
    if bpp.is_none() || !plain {
        static ONCE: std::sync::Once = std::sync::Once::new();
        ONCE.call_once(|| {
            tracing::warn!(
                "bake check: a bake target of a kind not read back (format, samples or dimension)"
            )
        });
    }
    bpp.filter(|_| plain)
}

/// Records the copy of `rect` of subresource `sub` of `texture` into
/// `buffer`, rows `pitch` bytes apart.
fn record_copy(
    list: &crate::host::HostList,
    texture: &ID3D12Resource,
    buffer: &ID3D12Resource,
    (sub, format): (u32, windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT),
    rect: [u32; 4],
    pitch: u32,
) {
    let to = D3D12_TEXTURE_COPY_LOCATION {
        // SAFETY: a borrowed pointer the location never releases.
        pResource: unsafe { std::mem::transmute_copy(buffer) },
        Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
        Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
            PlacedFootprint: D3D12_PLACED_SUBRESOURCE_FOOTPRINT {
                Offset: 0,
                Footprint: D3D12_SUBRESOURCE_FOOTPRINT {
                    Format: format,
                    Width: rect[2],
                    Height: rect[3],
                    Depth: 1,
                    RowPitch: pitch,
                },
            },
        },
    };
    let from = D3D12_TEXTURE_COPY_LOCATION {
        // SAFETY: as above.
        pResource: unsafe { std::mem::transmute_copy(texture) },
        Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
        Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
            SubresourceIndex: sub,
        },
    };
    let [x, y, w, h] = rect;
    let area = D3D12_BOX {
        left: x,
        top: y,
        front: 0,
        right: x + w,
        bottom: y + h,
        back: 1,
    };
    // SAFETY: an open list; the target is in the copy-source state and
    // the buffer holds the rectangle's rows.
    unsafe {
        list.list
            .CopyTextureRegion(&to, 0, 0, 0, &from, Some(&area))
    };
}
