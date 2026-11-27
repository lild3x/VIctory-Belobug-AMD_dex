//! Records the planes' draws onto the swap chain's buffer.

use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Direct3D::D3D_PRIMITIVE_TOPOLOGY;
use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;

use super::ready::{Ready, barriers, prepared};
use super::{HELD, Layer, Pass, Pipeline, Planes, VIEWS, pass};
use crate::host::{Host, transition};

/// Records the draws of `ready` onto `back`, a render target of `size`.
fn record(
    host: &Host,
    list: &ID3D12GraphicsCommandList,
    back: &ID3D12Resource,
    size: (u32, u32),
    (pass, (root, pipeline)): (&Pass, &Pipeline),
    ready: &[Ready],
    black: bool,
) {
    let target = host.rtv(Some(back), None);
    // SAFETY: an open list; slots of our heap; live resources and objects
    // (the pass's own live as long as the process).
    unsafe {
        if black {
            list.ClearRenderTargetView(target, &[0.0, 0.0, 0.0, 1.0], None);
        }
        list.SetDescriptorHeaps(&[Some(pass.views.clone())]);
        list.SetGraphicsRootSignature(root);
        list.SetPipelineState(pipeline);
        list.OMSetRenderTargets(1, Some(&target), false, None);
        list.RSSetScissorRects(&[RECT {
            left: 0,
            top: 0,
            right: size.0 as i32,
            bottom: size.1 as i32,
        }]);
        list.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY(4));
        for r in ready {
            let slot = pass.next.fetch_add(1, std::sync::atomic::Ordering::Relaxed) % VIEWS;
            let view = D3D12_SHADER_RESOURCE_VIEW_DESC {
                Format: DXGI_FORMAT(r.format as i32),
                ViewDimension: D3D12_SRV_DIMENSION_TEXTURE2D,
                Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
                Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 {
                    Texture2D: D3D12_TEX2D_SRV {
                        MostDetailedMip: 0,
                        MipLevels: 1,
                        ..Default::default()
                    },
                },
            };
            let cpu = D3D12_CPU_DESCRIPTOR_HANDLE {
                ptr: pass.cpu + (slot * pass.step) as usize,
            };
            host.device
                .CreateShaderResourceView(r.texture, Some(&view), cpu);
            let [u, v, du, dv] = r.area.map(f32::to_bits);
            let constants = [u, v, du, dv, u32::from(r.srgb)];
            list.SetGraphicsRoot32BitConstants(0, 5, constants.as_ptr().cast(), 0);
            list.SetGraphicsRootDescriptorTable(
                1,
                D3D12_GPU_DESCRIPTOR_HANDLE {
                    ptr: pass.gpu + u64::from(slot * pass.step),
                },
            );
            let [x, y, w, h] = r.viewport;
            list.RSSetViewports(&[D3D12_VIEWPORT {
                TopLeftX: x,
                TopLeftY: y,
                Width: w,
                Height: h,
                MinDepth: 0.0,
                MaxDepth: 1.0,
            }]);
            list.DrawInstanced(3, 1, 0, 0);
        }
    }
}

/// Records onto `back` (a swap chain buffer of `size` and `format` in the
/// copy-destination state, holding the first plane's copy; `base` the first
/// plane, in the copy-source state) the draws of `planes`, each plane taken
/// to the readable state and back, and leaves `back` in the copy-source
/// state. A plane that cannot be drawn is left out (said once).
pub(crate) fn draw(
    host: &Host,
    list: &ID3D12GraphicsCommandList,
    back: &ID3D12Resource,
    base: &ID3D12Resource,
    size: (u32, u32),
    format: DXGI_FORMAT,
    planes: &Planes,
) {
    // Not the title's: the frame recorder leaves it out.
    #[cfg(feature = "diagnostics")]
    let _ours = crate::replay::record::unrecorded();
    let pass = pass(host);
    let pipeline = pass.and_then(|p| p.pipeline(host, format));
    let mut ready: Vec<Ready> = Vec::with_capacity(planes.layers.len());
    for layer in &planes.layers {
        match prepared(layer, base, size, &ready) {
            Some(r) if pipeline.is_some() => ready.push(r),
            _ => left_out(layer),
        }
    }
    let mut before = barriers(&ready, false);
    before.push(transition(
        back,
        D3D12_RESOURCE_STATE_COPY_DEST,
        D3D12_RESOURCE_STATE_RENDER_TARGET,
    ));
    let mut after = barriers(&ready, true);
    after.push(transition(
        back,
        D3D12_RESOURCE_STATE_RENDER_TARGET,
        D3D12_RESOURCE_STATE_COPY_SOURCE,
    ));
    // SAFETY: an open list and live resources in the states named.
    unsafe { list.ResourceBarrier(&before) };
    if let (Some(pass), Some(pipeline)) = (pass, &pipeline) {
        record(
            host,
            list,
            back,
            size,
            (pass, pipeline),
            &ready,
            planes.over_black,
        );
        let mut held = pass.held.lock().unwrap_or_else(|e| e.into_inner());
        held.extend(planes.layers.iter().map(|l| l.texture.clone()));
        let extra = held.len().saturating_sub(HELD);
        held.drain(..extra);
    }
    // SAFETY: as above.
    unsafe { list.ResourceBarrier(&after) };
}

/// Says once that a plane was left out, and its format.
fn left_out(layer: &Layer) {
    static ONCE: std::sync::Once = std::sync::Once::new();
    // SAFETY: a live resource.
    let format = unsafe { layer.texture.texture.GetDesc() }.Format.0;
    ONCE.call_once(|| {
        tracing::warn!(
            format,
            "a present plane left out: no view of its format, no pipeline, or it comes twice"
        )
    });
}
