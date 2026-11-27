//! Whether levels on demand are on ([`verdict`]): asked for, on a card of
//! tiled resources tier 2 or more, that makes a reserved texture of the
//! kind host copies are and cuts it into tiles ([`probe`]). Without one of
//! them host copies are made as before, from the first level viewed
//! (`resource.rs` `held_only`), and a line says why.

use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;

/// What [`verdict`] found.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Verdict {
    NotAsked,
    On,
    /// Asked for but off, and why.
    Off(String),
}

/// Levels on demand from the switch (`asked`), the card's tier (`None`:
/// not read) and, only if both allow them, `probe`.
pub(crate) fn verdict(
    asked: bool,
    tier: Option<i32>,
    probe: impl FnOnce() -> Result<(), String>,
) -> Verdict {
    if !asked {
        return Verdict::NotAsked;
    }
    match tier {
        None => Verdict::Off("tier_not_read".into()),
        Some(tier) if tier < 2 => Verdict::Off(format!("tier_{tier}_below_2")),
        Some(_) => match probe() {
            Ok(()) => Verdict::On,
            Err(why) => Verdict::Off(why),
        },
    }
}

/// Makes a reserved texture as host copies are made (`resource.rs`
/// `host_texture_as`): 1024x1024 BC7, 11 levels, the card's own layout of
/// 64 KiB tiles; and asks the card how it cuts it (`super::cut`).
pub(crate) fn probe(device: &ID3D12Device) -> Result<(), String> {
    const LEVELS: u16 = 11;
    let desc = D3D12_RESOURCE_DESC {
        Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
        Alignment: 0,
        Width: 1024,
        Height: 1024,
        DepthOrArraySize: 1,
        MipLevels: LEVELS,
        Format: DXGI_FORMAT_BC7_UNORM,
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        Layout: D3D12_TEXTURE_LAYOUT_64KB_UNDEFINED_SWIZZLE,
        Flags: D3D12_RESOURCE_FLAG_NONE,
    };
    let mut made: Option<ID3D12Resource> = None;
    // SAFETY: a plain creation; the out pointer is ours.
    unsafe {
        device.CreateReservedResource(&desc, D3D12_RESOURCE_STATE_COPY_DEST, None, &mut made)
    }
    .map_err(|e| format!("reserved_texture_hr_{:#010x}", e.code().0 as u32))?;
    let made = made.ok_or_else(|| "reserved_texture_none".to_owned())?;
    super::cut(device, &made, u32::from(LEVELS))
        .map(|_| ())
        .map_err(|why| format!("cut_{why}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn not_asked_is_off_without_a_probe() {
        assert_eq!(
            verdict(false, Some(4), || panic!("probed")),
            Verdict::NotAsked
        );
    }

    #[test]
    fn a_low_or_unknown_tier_is_off_without_a_probe() {
        assert_eq!(
            verdict(true, Some(1), || panic!("probed")),
            Verdict::Off("tier_1_below_2".into())
        );
        assert_eq!(
            verdict(true, None, || panic!("probed")),
            Verdict::Off("tier_not_read".into())
        );
    }

    /// On the card: the probe passes, and a texture placed in a heap, as a
    /// host copy in a block is, has no tiles to cut.
    #[test]
    #[ignore = "on the card: run it by name with --ignored --nocapture"]
    fn a_texture_in_a_heap_is_not_cut_but_a_reserved_one_is() {
        let mut device: Option<ID3D12Device> = None;
        // SAFETY: plain object creation on the default adapter.
        if unsafe {
            windows::Win32::Graphics::Direct3D12::D3D12CreateDevice(
                None,
                windows::Win32::Graphics::Direct3D::D3D_FEATURE_LEVEL_12_0,
                &mut device,
            )
        }
        .is_err()
        {
            eprintln!("no device; skipped");
            return;
        }
        let device = device.expect("device");
        assert_eq!(probe(&device), Ok(()));
        let heap_desc = D3D12_HEAP_DESC {
            SizeInBytes: 64 << 20,
            Properties: D3D12_HEAP_PROPERTIES {
                Type: D3D12_HEAP_TYPE_DEFAULT,
                ..Default::default()
            },
            Alignment: 0,
            Flags: D3D12_HEAP_FLAG_ALLOW_ONLY_NON_RT_DS_TEXTURES,
        };
        let mut heap: Option<ID3D12Heap> = None;
        let mut placed: Option<ID3D12Resource> = None;
        let desc = D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
            Width: 1024,
            Height: 1024,
            DepthOrArraySize: 1,
            MipLevels: 11,
            Format: DXGI_FORMAT_BC7_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            ..Default::default()
        };
        // SAFETY: plain creation in a heap of our own.
        unsafe {
            device.CreateHeap(&heap_desc, &mut heap).expect("heap");
            let heap = heap.as_ref().expect("heap");
            device
                .CreatePlacedResource(
                    heap,
                    0,
                    &desc,
                    D3D12_RESOURCE_STATE_COPY_DEST,
                    None,
                    &mut placed,
                )
                .expect("placed");
        }
        assert_eq!(
            super::super::cut(&device, placed.as_ref().expect("placed"), 11).err(),
            Some("no_tiles")
        );
    }

    #[test]
    fn the_probe_decides_on_a_card_of_tier_2_or_more() {
        assert_eq!(verdict(true, Some(4), || Ok(())), Verdict::On);
        assert_eq!(
            verdict(true, Some(2), || Err("cut_no_tiles".into())),
            Verdict::Off("cut_no_tiles".into())
        );
    }
}
