//! The planes a present names besides the first, laid over the first on the
//! swap chain's buffer as the console's display does: each scaled with a
//! linear filter from its source rectangle into its placement, with its
//! alpha (`VICTORY_PLANE_ALPHA`, premultiplied unless `straight`). One draw
//! of a triangle over the placement each; the pass is `PlanePass`'s way.

use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Mutex, OnceLock};

use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;

use super::Host;
use crate::queue::planes::Alpha;

/// A plane laid over the first: its texture, the state it is in (`u32::MAX`:
/// the one its lists leave it in, read when shown), its source rectangle and
/// its placement as the title gave them.
pub(crate) struct Layer {
    pub(crate) texture: Arc<crate::resource::HostTexture>,
    pub(crate) state: u32,
    pub(crate) source: Option<[i32; 4]>,
    pub(crate) placement: Option<[f32; 4]>,
}

/// What a present lays over the first plane's copy, in order, or over black.
#[derive(Default)]
pub(crate) struct Planes {
    pub(crate) over_black: bool,
    pub(crate) layers: Vec<Layer>,
}

impl Planes {
    /// With the states not known when the present was queued read now.
    pub(crate) fn settled(mut self) -> Planes {
        for l in &mut self.layers {
            if l.state == u32::MAX {
                l.state = l.texture.state.load(Ordering::Relaxed);
            }
        }
        self
    }
}

const SOURCE: &str = r#"
#define RS "RootConstants(num32BitConstants=5, b0), DescriptorTable(SRV(t0), visibility = SHADER_VISIBILITY_PIXEL), StaticSampler(s0, filter = FILTER_MIN_MAG_MIP_LINEAR, addressU = TEXTURE_ADDRESS_CLAMP, addressV = TEXTURE_ADDRESS_CLAMP, addressW = TEXTURE_ADDRESS_CLAMP, visibility = SHADER_VISIBILITY_PIXEL)"
cbuffer Place : register(b0) { float4 area; uint srgb; };
Texture2D<float4> plane : register(t0);
SamplerState smooth : register(s0);
struct Corner { float4 at : SV_Position; float2 uv : TEXCOORD0; };
Corner corner(uint i : SV_VertexID) {
    float2 c = float2(float(i & 1), float(i >> 1)) * 2.0;
    Corner o;
    o.at = float4(c.x * 2.0 - 1.0, 1.0 - c.y * 2.0, 0.0, 1.0);
    o.uv = area.xy + c * area.zw;
    return o;
}
[RootSignature(RS)]
float4 shade(Corner c) : SV_Target {
    float4 p = plane.SampleLevel(smooth, c.uv, 0.0);
    if (srgb != 0) {
        float3 lo = p.rgb * 12.92;
        float3 hi = 1.055 * pow(max(p.rgb, 0.0), 1.0 / 2.4) - 0.055;
        p.rgb = lerp(hi, lo, step(p.rgb, 0.0031308));
    }
    return p;
}
"#;

/// Views of the planes drawn, a ring; they must last until the present's
/// list has run, and the textures with them (held in [`Pass::held`]).
const VIEWS: u32 = 256;
const HELD: usize = 32;

type Pipeline = (ID3D12RootSignature, ID3D12PipelineState);

struct Pass {
    views: ID3D12DescriptorHeap,
    cpu: usize,
    gpu: u64,
    step: u32,
    next: AtomicU32,
    made: Mutex<Vec<(i32, Option<Pipeline>)>>,
    held: Mutex<std::collections::VecDeque<Arc<crate::resource::HostTexture>>>,
    alpha: Alpha,
}

// SAFETY: D3D12 objects are free-threaded.
unsafe impl Send for Pass {}
// SAFETY: as above.
unsafe impl Sync for Pass {}

fn pass(host: &Host) -> Option<&'static Pass> {
    static PASS: OnceLock<Option<Pass>> = OnceLock::new();
    PASS.get_or_init(|| {
        let kind = D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV;
        let alpha = Alpha::of(std::env::var("VICTORY_PLANE_ALPHA").ok().as_deref());
        tracing::info!(?alpha, "present planes after the first are laid over it (VICTORY_PRESENT_PLANES=0: not)");
        // SAFETY: plain heap creation and queries.
        unsafe {
            let desc = D3D12_DESCRIPTOR_HEAP_DESC { Type: kind, NumDescriptors: VIEWS, Flags: D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE, NodeMask: 0 };
            let views: ID3D12DescriptorHeap = host.device.CreateDescriptorHeap(&desc).ok()?;
            Some(Pass {
                cpu: views.GetCPUDescriptorHandleForHeapStart().ptr,
                gpu: views.GetGPUDescriptorHandleForHeapStart().ptr,
                step: host.device.GetDescriptorHandleIncrementSize(kind),
                views,
                next: AtomicU32::new(0),
                made: Mutex::default(),
                held: Mutex::default(),
                alpha,
            })
        }
    })
    .as_ref()
}

/// How a plane's colour and alpha go over what lies under it.
fn blend(alpha: Alpha) -> D3D12_RENDER_TARGET_BLEND_DESC {
    D3D12_RENDER_TARGET_BLEND_DESC {
        BlendEnable: true.into(),
        SrcBlend: if alpha == Alpha::Straight { D3D12_BLEND_SRC_ALPHA } else { D3D12_BLEND_ONE },
        DestBlend: D3D12_BLEND_INV_SRC_ALPHA,
        BlendOp: D3D12_BLEND_OP_ADD,
        SrcBlendAlpha: D3D12_BLEND_ONE,
        DestBlendAlpha: D3D12_BLEND_INV_SRC_ALPHA,
        BlendOpAlpha: D3D12_BLEND_OP_ADD,
        LogicOp: D3D12_LOGIC_OP_NOOP,
        RenderTargetWriteMask: D3D12_COLOR_WRITE_ENABLE_ALL.0 as u8,
        ..Default::default()
    }
}

/// The pass's root signature and pipeline for targets of `format`.
fn make(host: &Host, format: DXGI_FORMAT, alpha: Alpha) -> windows::core::Result<Pipeline> {
    use windows::core::s;
    let vs = super::compile(SOURCE, s!("corner"), s!("vs_5_1"))?;
    let ps = super::compile(SOURCE, s!("shade"), s!("ps_5_1"))?;
    let code = |b: &[u8]| D3D12_SHADER_BYTECODE { pShaderBytecode: b.as_ptr().cast(), BytecodeLength: b.len() };
    let mut formats = [DXGI_FORMAT_UNKNOWN; 8];
    formats[0] = format;
    // SAFETY: the root signature is inside the pixel shader; the description
    // points at live data and never releases its pointer.
    unsafe {
        let root: ID3D12RootSignature = host.device.CreateRootSignature(0, &ps[..])?;
        let mut blends = D3D12_BLEND_DESC::default();
        blends.RenderTarget[0] = blend(alpha);
        let desc = D3D12_GRAPHICS_PIPELINE_STATE_DESC {
            pRootSignature: std::mem::transmute_copy(&root),
            VS: code(&vs[..]),
            PS: code(&ps[..]),
            BlendState: blends,
            SampleMask: u32::MAX,
            RasterizerState: D3D12_RASTERIZER_DESC { FillMode: D3D12_FILL_MODE_SOLID, CullMode: D3D12_CULL_MODE_NONE, DepthClipEnable: true.into(), ..Default::default() },
            PrimitiveTopologyType: D3D12_PRIMITIVE_TOPOLOGY_TYPE_TRIANGLE,
            NumRenderTargets: 1,
            RTVFormats: formats,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            ..Default::default()
        };
        let pipeline: ID3D12PipelineState = host.device.CreateGraphicsPipelineState(&desc)?;
        Ok((root, pipeline))
    }
}

impl Pass {
    fn pipeline(&self, host: &Host, format: DXGI_FORMAT) -> Option<Pipeline> {
        let mut made = self.made.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((_, p)) = made.iter().find(|m| m.0 == format.0) {
            return p.clone();
        }
        let p = make(host, format, self.alpha)
            .inspect_err(|e| tracing::warn!(error = %e, format = format.0, "no pipeline to lay present planes over the first: the first alone is shown"))
            .ok();
        made.push((format.0, p.clone()));
        p
    }
}

mod draw;
mod ready;
#[cfg(test)]
mod tests;
pub(super) use draw::draw;
