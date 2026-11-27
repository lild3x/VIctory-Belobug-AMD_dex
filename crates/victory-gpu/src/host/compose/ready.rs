//! The planes made ready to draw: sampled through a view of their format,
//! taken to the readable state and back.

use windows::Win32::Graphics::Direct3D12::*;

use super::Layer;
use crate::host::transition;
use crate::queue::planes::{placement, sampled, source, view_format};

/// The state a plane is sampled in (pixel shader resource), and the one the
/// first plane is in while it is shown.
const READABLE: u32 = 0x80;
const COPY_SOURCE: u32 = 0x800;

/// A plane ready to draw: its texture, state, view format, whether that is
/// sRGB, what of it is sampled and where it lands.
pub(super) struct Ready<'a> {
    pub(super) texture: &'a ID3D12Resource,
    pub(super) state: u32,
    pub(super) format: u32,
    pub(super) srgb: bool,
    pub(super) area: [f32; 4],
    pub(super) viewport: [f32; 4],
}

/// `layer` ready to draw over a `size` buffer, unless it cannot be sampled
/// or comes again (`base`: the first plane, in the copy-source state).
pub(super) fn prepared<'a>(
    layer: &'a Layer,
    base: &ID3D12Resource,
    size: (u32, u32),
    earlier: &[Ready],
) -> Option<Ready<'a>> {
    let texture = &layer.texture.texture;
    // SAFETY: a live resource.
    let desc = unsafe { texture.GetDesc() };
    let (format, srgb) = view_format(desc.Format.0 as u32)?;
    let denied = desc.Flags.0 & D3D12_RESOURCE_FLAG_DENY_SHADER_RESOURCE.0 != 0;
    if denied || earlier.iter().any(|r| r.texture == texture) {
        return None;
    }
    let state = if texture == base {
        COPY_SOURCE
    } else {
        layer.state
    };
    let (w, h) = (desc.Width as u32, desc.Height);
    let area = sampled(source(layer.source, w, h), w, h);
    Some(Ready {
        texture,
        state,
        format,
        srgb,
        area,
        viewport: placement(layer.placement, size.0, size.1),
    })
}

/// Barriers taking the planes not readable yet to the readable state, or
/// (`back`) back to theirs.
pub(super) fn barriers(ready: &[Ready], back: bool) -> Vec<D3D12_RESOURCE_BARRIER> {
    let states = |s: u32| D3D12_RESOURCE_STATES(s as i32);
    ready
        .iter()
        .filter(|r| r.state & READABLE == 0)
        .map(|r| {
            let (from, to) = if back {
                (READABLE, r.state)
            } else {
                (r.state, READABLE)
            };
            transition(r.texture, states(from), states(to))
        })
        .collect()
}

