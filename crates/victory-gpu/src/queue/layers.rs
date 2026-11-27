//! The planes a present names besides the first, taken from the title's
//! memory when it calls (the line of submissions may show them later, on a
//! thread of ours). Its memory is read through the kernel: a description,
//! pointer or resource that is not what it should be gives today's present
//! (the first plane alone), said once.

use super::planes::{Desc, STRIDE, rect, view_rect};
use crate::host::compose::{Layer, Planes};

/// Planes taken at most.
const MOST: u32 = 4;

/// `len` bytes at `at`, or as many readable 8-byte pieces from the start as
/// there are (none at 0).
pub(super) fn peek(at: u64, len: usize) -> Vec<u8> {
    use windows_sys::Win32::System::Diagnostics::Debug::ReadProcessMemory;
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    if at == 0 {
        return Vec::new();
    }
    let read = |from: u64, to: &mut [u8]| {
        let mut done = 0;
        // SAFETY: the destination is ours; the kernel checks the source.
        let ok = unsafe {
            ReadProcessMemory(
                GetCurrentProcess(),
                from as usize as *const _,
                to.as_mut_ptr().cast(),
                to.len(),
                &mut done,
            )
        };
        ok != 0 && done == to.len()
    };
    let mut out = vec![0u8; len];
    if read(at, &mut out) {
        return out;
    }
    let mut got = 0;
    while got + 8 <= len && read(at + got as u64, &mut out[got..got + 8]) {
        got += 8;
    }
    out.truncate(got);
    out
}

/// The word at `at`, if readable.
pub(super) fn peek_word(at: u64) -> Option<u64> {
    Some(u64::from_le_bytes(peek(at, 8).get(..8)?.try_into().ok()?))
}

/// Says once why the planes after the first are not shown.
fn refused(why: &str, planes: u32) {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| tracing::warn!(planes, "present planes after the first not shown: {why}"));
}

/// Says, for the first few that differ, what a plane names that we do not
/// heed: a colour space, a scale filter (ours is linear), extended
/// descriptions, flags.
fn unheeded(i: usize, d: &Desc) {
    static SEEN: std::sync::Mutex<Vec<[u32; 4]>> = std::sync::Mutex::new(Vec::new());
    let what = [d.color_space, d.filter, d.extended_count, d.flags];
    let mut seen = SEEN.lock().unwrap_or_else(|e| e.into_inner());
    if seen.len() < 8 && !seen.contains(&what) {
        seen.push(what);
        tracing::info!(
            plane = i,
            token = format_args!("{:#x}", d.token),
            colour_space = d.color_space,
            filter = d.filter,
            extended = d.extended_count,
            extended_at = format_args!("{:#x}", d.extended),
            flags = format_args!("{:#x}", d.flags),
            "a present plane names these; laid over the first with a linear filter, in no colour space of its own"
        );
    }
}

/// Plane `i` of those at `at` as a layer (`thin`: in the state its lists
/// leave it in when shown), or why not.
fn layer(at: u64, i: usize, thin: bool) -> Result<Layer, &'static str> {
    let d = Desc::parse(&peek(at + (i * STRIDE) as u64, STRIDE))
        .ok_or("a description is not readable")?;
    unheeded(i, &d);
    if d.count == 0 {
        return Err("a plane has no resource");
    }
    let first = peek_word(d.resources).ok_or("a plane's resources are not readable")?;
    if first == 0 || peek_word(first) != Some(crate::resource::resource_table()) {
        return Err("a plane's resource is not one of ours");
    }
    let texture = crate::resource::host_copy(first as usize as super::This)
        .ok_or("a plane's resource has no host texture")?;
    let state = if thin {
        u32::MAX
    } else {
        texture.state.load(std::sync::atomic::Ordering::Relaxed)
    };
    let source = (d.sources != 0)
        .then(|| rect(&peek(d.sources, 16)))
        .flatten();
    let placement = (d.placement != 0)
        .then(|| view_rect(&peek(d.placement, 16)))
        .flatten();
    Ok(Layer {
        texture,
        state,
        source,
        placement,
    })
}

/// What a present of `planes` planes at `at` lays over the first plane's
/// copy, or over black (`VICTORY_PLANE_ORDER=reversed`): nothing with one
/// plane or with `VICTORY_PRESENT_PLANES=0`.
pub(super) fn planes(planes: u32, at: *const u8, thin: bool) -> Planes {
    if planes < 2 || at.is_null() || !crate::toggled!("VICTORY_PRESENT_PLANES") {
        return Planes::default();
    }
    static ORDER: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();
    let order = ORDER.get_or_init(|| std::env::var("VICTORY_PLANE_ORDER").ok());
    let (over_base, order) = super::planes::order(planes.min(MOST) as usize, order.as_deref());
    let mut layers = Vec::with_capacity(order.len());
    for i in order {
        match layer(at as u64, i, thin) {
            Ok(layer) => layers.push(layer),
            Err(why) => {
                refused(why, planes);
                return Planes::default();
            }
        }
    }
    Planes {
        over_black: !over_base,
        layers,
    }
}
