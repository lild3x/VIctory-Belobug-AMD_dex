//! Diagnostics: what the title's present passes (`VICTORY_PRESENT_PLANES_LOG=1`),
//! a line whenever it changes. The title's memory is read through the kernel,
//! so a pointer to nothing readable gives fewer bytes, never a fault.

use super::layers::{peek, peek_word};
use super::planes::{Desc, STRIDE, hex, rect, view_rect};

/// The planes described at most; bytes of the present's parameters shown.
const MOST_PLANES: usize = 4;
const PARAMETERS: usize = 0x40;
/// Lines at most.
const MOST_LINES: u32 = 64;

/// What the line says of a plane's first resource, and its size and format.
fn first_resource(d: &Desc) -> (u64, String, [u32; 3]) {
    let Some(first) = peek_word(d.resources) else {
        return (0, "unreadable".into(), [0; 3]);
    };
    if first == 0 || peek_word(first) != Some(crate::resource::resource_table()) {
        return (first, "not one of our resources".into(), [0; 3]);
    }
    let Some(copy) = crate::resource::made_copy(first as usize as super::This) else {
        return (first, "no host copy".into(), [0; 3]);
    };
    // SAFETY: a live resource.
    let desc = unsafe { copy.texture.GetDesc() };
    let size = [desc.Width as u32, desc.Height, desc.Format.0 as u32];
    let state = copy.state.load(std::sync::atomic::Ordering::Relaxed);
    (
        first,
        format!("{}x{} f{} state {state:#x}", size[0], size[1], size[2]),
        size,
    )
}

/// One plane in words, and what of it is compared with the last line.
fn plane(i: usize, d: &Desc) -> (String, Vec<u64>) {
    let (first, what, size) = first_resource(d);
    let source = (d.sources != 0)
        .then(|| rect(&peek(d.sources, 16)))
        .flatten();
    let placement = (d.placement != 0)
        .then(|| view_rect(&peek(d.placement, 16)))
        .flatten();
    let text = format!(
        "plane {i}: token {:#x} count {} resources at {:#x} first {first:#x} {what}; sources at {:#x} {source:?}; \
         placement at {:#x} {placement:?}; colour space {} filter {} extended {} at {:#x}; flags {:#x}",
        d.token,
        d.count,
        d.resources,
        d.sources,
        d.placement,
        d.color_space,
        d.filter,
        d.extended_count,
        d.extended,
        d.flags
    );
    let mut key = vec![
        u64::from(d.count),
        u64::from(size[0]),
        u64::from(size[1]),
        u64::from(size[2]),
    ];
    key.extend(source.into_iter().flatten().map(|v| u64::from(v as u32)));
    key.extend(
        placement
            .into_iter()
            .flatten()
            .map(|v| u64::from(v.to_bits())),
    );
    key.extend([
        u64::from(d.color_space),
        u64::from(d.filter),
        u64::from(d.extended_count),
        u64::from(d.flags),
    ]);
    (text, key)
}

/// Logs what present `frame` was given, if it differs from the last line's.
pub(super) fn told(frame: u64, planes: u32, at: *const u8, parameters: *const u8) {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    if !*ON.get_or_init(|| crate::switch::on("VICTORY_PRESENT_PLANES_LOG")) {
        return;
    }
    static LAST: std::sync::Mutex<(Vec<u64>, u32)> = std::sync::Mutex::new((Vec::new(), 0));
    let shown = (planes as usize).min(MOST_PLANES);
    let bytes = peek(at as u64, shown * STRIDE + 16);
    let mut texts = Vec::new();
    let mut key = vec![u64::from(planes)];
    for i in 0..shown {
        let Some(d) = bytes.get(i * STRIDE..).and_then(Desc::parse) else {
            texts.push(format!("plane {i}: unreadable"));
            break;
        };
        let (text, more) = plane(i, &d);
        texts.push(text);
        key.extend(more);
    }
    let given = peek(parameters as u64, PARAMETERS);
    // The parameters but their pointer to extended descriptions (@0x10).
    key.extend(
        given
            .iter()
            .take(0x10)
            .chain(given.iter().skip(0x18).take(8))
            .map(|&b| u64::from(b)),
    );
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    if last.0 == key || last.1 >= MOST_LINES {
        return;
    }
    last.0 = key;
    last.1 += 1;
    tracing::info!(
        frame,
        planes,
        at = format_args!("{:#x}", at as usize),
        parameters_at = format_args!("{:#x}", parameters as usize),
        "present planes: {}; plane bytes ({} read, stride {STRIDE:#x}): {}; parameters' bytes: {}",
        texts.join(" | "),
        bytes.len(),
        hex(&bytes),
        hex(&given)
    );
}
